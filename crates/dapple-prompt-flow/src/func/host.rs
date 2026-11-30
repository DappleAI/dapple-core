//! Bridge between our JSON-shaped task handlers and the dataflow-rs 4 engine.
//!
//! dataflow-rs 4 replaced the 3.x handler API (`AsyncFunctionHandler::execute`
//! over a `serde_json`-backed `Message`) with a `Function` trait whose calls
//! read and write the run's context as `datavalue::OwnedDataValue` through a
//! `Ctx`, and whose `input` is compiled into a typed `FunctionConfig`.
//!
//! Our handlers take free-form JSON `input` (a nushell task's `script`,
//! `input_path`, `output_path`, …) and work on `serde_json::Value` throughout
//! (the nushell engine converts from it, the dispatch runner persists it), so
//! this module keeps that shape:
//!
//! * [`AsyncFunctionHandler`] — the crate's handler trait: a JSON
//!   [`FlowMessage`] plus the task's raw `input`.
//! * [`HostFunction`] — the `dataflow_rs::Function` that runs one handler:
//!   it snapshots the context roots into a [`FlowMessage`], calls the
//!   handler, and writes the roots back. dataflow-rs drops a call's writes
//!   when it returns `Err`, exactly like a failed 4.x built-in.
//! * [`FlowEngine`] — builds an engine from workflow JSON plus a handler map,
//!   and runs a [`FlowMessage`] through it, returning the stopping error the
//!   way 3.x's `process_message` did.

use async_trait::async_trait;
use dataflow_rs::datavalue::OwnedDataValue;
use dataflow_rs::expr::{CompileCx, ExprVisitor, FieldSpec, Path, Resolver};
use dataflow_rs::function::FunctionConfig;
use dataflow_rs::{Ctx, Engine, Function, Message, Outcome};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// The error type handlers and the engine report.
pub use dataflow_rs::{Error, Result};

static DATA: LazyLock<Path> = LazyLock::new(|| "data".parse().expect("data is a root path"));
static METADATA: LazyLock<Path> =
    LazyLock::new(|| "metadata".parse().expect("metadata is a root path"));
static TEMP_DATA: LazyLock<Path> =
    LazyLock::new(|| "temp_data".parse().expect("temp_data is a root path"));

/// A message's three context roots, as JSON objects, plus its payload.
#[derive(Clone, Debug)]
pub struct FlowMessage {
    payload: Value,
    data: Value,
    metadata: Value,
    temp_data: Value,
}

impl FlowMessage {
    /// A message carrying `payload`, with empty `data`, `metadata` and `temp_data`.
    pub fn new(payload: Value) -> Self {
        Self::with_parts(payload, json!({}), json!({}))
    }

    /// A message seeded with `data` and `metadata`. A non-object seed is
    /// replaced by `{}`, as dataflow-rs ignores one.
    pub fn with_parts(payload: Value, data: Value, metadata: Value) -> Self {
        Self {
            payload,
            data: object_or_empty(data),
            metadata: object_or_empty(metadata),
            temp_data: json!({}),
        }
    }

    pub fn payload(&self) -> &Value {
        &self.payload
    }
    pub fn data(&self) -> &Value {
        &self.data
    }
    pub fn data_mut(&mut self) -> &mut Value {
        &mut self.data
    }
    pub fn metadata(&self) -> &Value {
        &self.metadata
    }
    pub fn metadata_mut(&mut self) -> &mut Value {
        &mut self.metadata
    }
    pub fn temp_data(&self) -> &Value {
        &self.temp_data
    }
    pub fn temp_data_mut(&mut self) -> &mut Value {
        &mut self.temp_data
    }
}

fn object_or_empty(v: Value) -> Value {
    if v.is_object() { v } else { json!({}) }
}

/// A task handler: runs one task over a [`FlowMessage`].
///
/// Returns the task's HTTP-like status (`200` for success; a `4xx` is a
/// rejection and a `5xx` a failure, under the task's policies), or an
/// [`Error`] that fails the task. Writes made before an `Err` are dropped.
#[async_trait]
pub trait AsyncFunctionHandler: Send + Sync {
    async fn execute(&self, message: &mut FlowMessage, input: &Value) -> Result<u16>;
}

/// A shared handler map, keyed by the function name workflows call.
pub type HandlerMap = HashMap<String, Arc<dyn AsyncFunctionHandler + Send + Sync>>;

/// A task's `function.input`, kept as the JSON it was authored as.
///
/// Our handlers read free-form input at call time, so the config compiles
/// any object (or `null`) and declares no fields: dataflow-rs neither lints
/// nor evaluates it. Nushell scripts inside it are not JSONLogic.
#[derive(Debug)]
pub struct RawInput(Value);

impl RawInput {
    pub fn get(&self) -> &Value {
        &self.0
    }
}

impl FunctionConfig for RawInput {
    fn compile(input: &Value, cx: &mut CompileCx<'_>) -> Option<Self> {
        match input {
            Value::Null => Some(Self(json!({}))),
            Value::Object(_) => Some(Self(input.clone())),
            _ => {
                cx.issue(
                    dataflow_rs::program::IssueCode::InputParse,
                    "expected an object or null",
                );
                None
            }
        }
    }

    fn visit(&self, _v: &mut dyn ExprVisitor) {}

    fn fields() -> &'static [FieldSpec] {
        &[]
    }

    fn resolve(&self, _r: &mut dyn Resolver) -> Result<OwnedDataValue> {
        Ok(OwnedDataValue::from(&self.0))
    }
}

/// The dataflow-rs `Function` that runs one [`AsyncFunctionHandler`].
pub struct HostFunction(pub Arc<dyn AsyncFunctionHandler + Send + Sync>);

fn root_json(ctx: &Ctx<'_>, root: &Path) -> Value {
    ctx.get(root)
        .map(|v| v.to_serde_value())
        .unwrap_or_else(|| json!({}))
}

impl Function for HostFunction {
    type Config = RawInput;

    async fn call(&self, ctx: &mut Ctx<'_>, cfg: &RawInput) -> Result<Outcome> {
        let mut message = FlowMessage {
            payload: ctx.payload().to_serde_value(),
            data: root_json(ctx, &DATA),
            metadata: root_json(ctx, &METADATA),
            temp_data: root_json(ctx, &TEMP_DATA),
        };

        let status = self.0.execute(&mut message, cfg.get()).await?;

        let FlowMessage {
            data,
            metadata,
            temp_data,
            ..
        } = message;
        ctx.set(&DATA, OwnedDataValue::from(data))?;
        ctx.set(&METADATA, OwnedDataValue::from(metadata))?;
        ctx.set(&TEMP_DATA, OwnedDataValue::from(temp_data))?;

        Ok(match status {
            200 => Outcome::Ok,
            s => Outcome::Status(s),
        })
    }
}

/// A compiled dataflow-rs engine over our handlers.
pub struct FlowEngine {
    engine: Engine,
}

impl FlowEngine {
    /// Compile `workflows` (dataflow-rs workflow JSON; 3.x spellings are
    /// accepted through its compat reader) with `handlers` registered by name.
    pub fn build<'a>(
        workflows: &[Value],
        handlers: impl IntoIterator<
            Item = (&'a String, &'a Arc<dyn AsyncFunctionHandler + Send + Sync>),
        >,
    ) -> Result<Self> {
        let mut builder = Engine::builder();
        for (name, handler) in handlers {
            builder = builder.register(name, HostFunction(handler.clone()));
        }
        for wf in workflows {
            builder = builder.workflow_json(wf);
        }
        let engine = builder.build().map_err(|issues| {
            let detail = issues
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            Error::service("WORKFLOW_REJECTED", format!("workflow rejected: {detail}"))
        })?;
        Ok(Self { engine })
    }

    /// Run `message` through the engine's workflows.
    ///
    /// The message's roots are updated with the run's context on every
    /// outcome. `Err` is the error that stopped the run (a failed task under
    /// the default `on_failure: fail`), a timeout or a cancellation, as
    /// 3.x's `process_message` returned.
    pub async fn process_message(&self, message: &mut FlowMessage) -> Result<()> {
        let mut msg = Message::from_parts(
            OwnedDataValue::from(&message.payload),
            OwnedDataValue::from(&message.data),
            OwnedDataValue::from(&message.metadata),
        );
        if !message.temp_data.as_object().is_some_and(|o| o.is_empty()) {
            msg.context_mut()
                .set(&TEMP_DATA, OwnedDataValue::from(&message.temp_data))?;
        }

        let run = self.engine.run(&mut msg).await;

        let ctx = msg.context();
        message.data = ctx.data().to_serde_value();
        message.metadata = ctx.metadata().to_serde_value();
        message.temp_data = ctx.temp_data().to_serde_value();

        run.into_result().map(|_| ())
    }
}
