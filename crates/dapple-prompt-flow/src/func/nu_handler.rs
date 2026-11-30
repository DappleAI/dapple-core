use async_trait::async_trait;
use dapple_data::DbPool;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::engine::{NuErrorClass, NuOutput, StepEngine};
use crate::func::host::{AsyncFunctionHandler, Error, FlowMessage, Result};

/// The engine error code a nushell task failure carries when re-running the
/// same script cannot succeed (see [`NuErrorClass::Deterministic`]).
pub const NU_DETERMINISTIC_ERROR: &str = "NU_DETERMINISTIC_ERROR";
/// The engine error code of a nushell task failure that may succeed on retry.
pub const NU_TRANSIENT_ERROR: &str = "NU_TRANSIENT_ERROR";

/// The nushell failure class (`"deterministic"` | `"transient"`) an engine
/// error carries, or `None` for a failure that did not come from a nushell task.
///
/// The class rides the error's code: dataflow-rs drops a failed call's message
/// writes, so it can no longer ride `metadata.error_class` out of the run.
pub fn error_class(e: &Error) -> Option<&'static str> {
    match e.code() {
        NU_DETERMINISTIC_ERROR => Some(NuErrorClass::Deterministic.as_str()),
        NU_TRANSIENT_ERROR => Some(NuErrorClass::Transient.as_str()),
        _ => None,
    }
}

#[allow(dead_code)]
pub struct NuFunction {
    pool: Option<DbPool>,
    engine: Arc<RwLock<StepEngine>>,
}

impl NuFunction {
    pub fn new_with_pool(pool: DbPool) -> Self {
        Self {
            pool: Some(pool),
            engine: Arc::new(RwLock::new(StepEngine::new())),
        }
    }

    pub fn new() -> Self {
        Self {
            pool: None,
            engine: Arc::new(RwLock::new(StepEngine::new())),
        }
    }

    pub fn new_with_engine(engine: Arc<RwLock<StepEngine>>) -> Self {
        Self { pool: None, engine }
    }
}

impl Default for NuFunction {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AsyncFunctionHandler for NuFunction {
    async fn execute(&self, message: &mut FlowMessage, input: &Value) -> Result<u16> {
        let script = input.get("script").and_then(Value::as_str).unwrap_or("");
        let input_path = input.get("input_path").and_then(Value::as_str);
        let output_path = input
            .get("output_path")
            .and_then(Value::as_str)
            .unwrap_or("data.nu_output");

        // Resolve input value from message.data if provided. The default
        // (no input_path) borrows the whole message data — the engine converts
        // it straight to a nu Value, so no further copy of the multi-MB journey
        // context is made here (the host bridge already holds one JSON copy).
        let input_val: &Value = if let Some(ip) = input_path {
            if let Some(key) = ip.strip_prefix("data.") {
                message.data().get(key).unwrap_or(&Value::Null)
            } else if let Some(key) = ip.strip_prefix("metadata.") {
                message.metadata().get(key).unwrap_or(&Value::Null)
            } else {
                &Value::Null
            }
        } else {
            // If no input_path, pass the entire data as input
            message.data()
        };

        // Execute via StepEngine
        let mut engine = self.engine.write().await;
        log::debug!(
            "NuFunction: executing script (len={}), input_val keys={:?}, metadata keys={:?}",
            script.len(),
            input_val.as_object().map(|o| o.keys().collect::<Vec<_>>()),
            message
                .metadata()
                .as_object()
                .map(|o| o.keys().collect::<Vec<_>>()),
        );
        let result = engine.execute_script(script, input_val, Some(message.metadata()));

        match result {
            Ok(NuOutput { payload, signals }) => {
                // Write payload to output_path
                if let Some(k) = output_path.strip_prefix("data.")
                    && let Some(map) = message.data_mut().as_object_mut()
                {
                    map.insert(k.to_string(), payload);
                }

                // Write signals to metadata.signals.*
                if !signals.is_empty()
                    && let Some(meta_map) = message.metadata_mut().as_object_mut()
                {
                    let signals_obj = meta_map
                        .entry("signals".to_string())
                        .or_insert_with(|| json!({}));
                    if let Some(sig_map) = signals_obj.as_object_mut() {
                        for (key, value) in signals {
                            sig_map.insert(key, value);
                        }
                    }
                }

                Ok(200)
            }
            Err(e) => {
                log::error!(
                    "NuFunction: script execution failed: {:?}, script_first_100={:?}",
                    e,
                    &script[..script.len().min(100)]
                );
                // The retryability class rides the error's code: dataflow-rs drops a
                // failed call's message writes, so `metadata.error_class` would never
                // leave the run. The dispatch runner's failure arm reads it back with
                // `error_class()` and stamps it on the failed event's context_metadata
                // (ROOT, never inside `signals` — the external /task_attempts surface
                // projects `signals` verbatim), where the auto-dispatch retry gate reads it.
                let class = e.error_class();
                let code = match class {
                    NuErrorClass::Deterministic => NU_DETERMINISTIC_ERROR,
                    NuErrorClass::Transient => NU_TRANSIENT_ERROR,
                };
                Err(Error::service(code, e.to_string())
                    .with_retryable(class == NuErrorClass::Transient))
            }
        }
    }
}
