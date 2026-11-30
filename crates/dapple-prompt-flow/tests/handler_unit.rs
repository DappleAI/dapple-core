use async_trait::async_trait;
use dapple_prompt_flow::func::host::{
    AsyncFunctionHandler, Error, FlowEngine, FlowMessage, HandlerMap, Result,
};
use dapple_prompt_flow::func::nu_handler::{NU_DETERMINISTIC_ERROR, NuFunction, error_class};
use dapple_prompt_flow::func::test_handler::TestFunction;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

fn one_task_workflow(function: &str, input: Value) -> Value {
    json!({
        "id": "wf_test",
        "name": "Test WF",
        "tasks": [
            {
                "id": "t1",
                "name": "run test",
                "function": { "name": function, "input": input }
            }
        ]
    })
}

fn handlers(name: &str, h: Arc<dyn AsyncFunctionHandler + Send + Sync>) -> HandlerMap {
    HashMap::from([(name.to_string(), h)])
}

#[tokio::test]
async fn test_handler_executes_and_mutates_message() -> TestResult {
    let engine = FlowEngine::build(
        &[one_task_workflow("test_fn", json!({}))],
        &handlers("test_fn", Arc::new(TestFunction)),
    )?;

    let mut message = FlowMessage::new(json!({}));
    engine.process_message(&mut message).await?;

    // ensure our handler updated the message at data.test_executed
    assert_eq!(message.data()["test_executed"], json!(true));
    Ok(())
}

/// Seeded data and metadata reach the handler with its raw input, and its
/// writes to every root come back out of the run.
#[tokio::test]
async fn handler_sees_seeded_roots_and_its_writes_survive() -> TestResult {
    struct Echo;
    #[async_trait]
    impl AsyncFunctionHandler for Echo {
        async fn execute(&self, message: &mut FlowMessage, input: &Value) -> Result<u16> {
            let seen = json!({
                "data": message.data()["seed"],
                "metadata": message.metadata()["conduit_url"],
                "input": input["k"],
            });
            message.data_mut()["seen"] = seen;
            message.metadata_mut()["signals"] = json!({ "echoed": true });
            Ok(200)
        }
    }

    let engine = FlowEngine::build(
        &[one_task_workflow("echo", json!({ "k": "v" }))],
        &handlers("echo", Arc::new(Echo)),
    )?;
    let mut message = FlowMessage::with_parts(
        json!({ "attempt_object_id": "a" }),
        json!({ "seed": 7 }),
        json!({ "conduit_url": "http://c" }),
    );
    engine.process_message(&mut message).await?;

    assert_eq!(
        message.data()["seen"],
        json!({ "data": 7, "metadata": "http://c", "input": "v" })
    );
    assert_eq!(message.data()["seed"], json!(7));
    assert_eq!(message.metadata()["signals"]["echoed"], json!(true));
    assert_eq!(message.metadata()["conduit_url"], json!("http://c"));
    Ok(())
}

/// A failing handler stops the run with its own error (as 3.x's
/// `process_message` returned it), and its writes are dropped.
#[tokio::test]
async fn handler_error_stops_run_and_drops_writes() -> TestResult {
    struct Fails;
    #[async_trait]
    impl AsyncFunctionHandler for Fails {
        async fn execute(&self, message: &mut FlowMessage, _input: &Value) -> Result<u16> {
            message.data_mut()["partial"] = json!(true);
            Err(Error::service("BOOM", "upstream exploded"))
        }
    }

    let engine = FlowEngine::build(
        &[one_task_workflow("fails", json!({}))],
        &handlers("fails", Arc::new(Fails)),
    )?;
    let mut message = FlowMessage::new(json!({}));
    let err = engine
        .process_message(&mut message)
        .await
        .expect_err("a failed task stops the run");

    assert_eq!(err.code(), "BOOM");
    assert_eq!(err.to_string(), "upstream exploded");
    assert!(message.data().get("partial").is_none());
    Ok(())
}

/// A handler's 5xx status is a failure under the default `on_failure: fail`.
#[tokio::test]
async fn handler_5xx_status_fails_the_run() -> TestResult {
    struct Status500;
    #[async_trait]
    impl AsyncFunctionHandler for Status500 {
        async fn execute(&self, _message: &mut FlowMessage, _input: &Value) -> Result<u16> {
            Ok(500)
        }
    }

    let engine = FlowEngine::build(
        &[one_task_workflow("s500", json!({}))],
        &handlers("s500", Arc::new(Status500)),
    )?;
    let mut message = FlowMessage::new(json!({}));
    assert!(engine.process_message(&mut message).await.is_err());
    Ok(())
}

/// A workflow naming an unregistered function is refused at build.
#[test]
fn unknown_function_is_rejected_at_build() {
    let err = FlowEngine::build(&[one_task_workflow("nope", json!({}))], &HashMap::new())
        .err()
        .expect("unregistered function must be refused");
    assert_eq!(err.code(), "WORKFLOW_REJECTED");
}

/// A nushell script error carries its retryability class on the engine
/// error's code — the dispatch runner stamps it on the failed event, where the
/// auto-dispatch retry gate reads it. A parse error is deterministic.
#[tokio::test]
async fn nu_failure_carries_error_class() -> TestResult {
    let engine = FlowEngine::build(
        &[one_task_workflow(
            "nushell",
            json!({ "script": "let x = (", "output_path": "data.out" }),
        )],
        &handlers("nushell", Arc::new(NuFunction::default())),
    )?;
    let mut message = FlowMessage::new(json!({}));
    let err = engine
        .process_message(&mut message)
        .await
        .expect_err("a nushell parse error fails the task");

    assert_eq!(err.code(), NU_DETERMINISTIC_ERROR);
    assert_eq!(error_class(&err), Some("deterministic"));
    assert!(!err.is_retryable());
    Ok(())
}

/// Errors that did not come from a nushell task carry no class.
#[test]
fn non_nu_errors_have_no_error_class() {
    assert_eq!(error_class(&Error::service("BOOM", "x")), None);
}
