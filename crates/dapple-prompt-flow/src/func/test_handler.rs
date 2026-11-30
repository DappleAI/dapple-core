use crate::func::host::{AsyncFunctionHandler, FlowMessage, Result};
use async_trait::async_trait;
use serde_json::{Value, json};

pub struct TestFunction;

#[async_trait]
impl AsyncFunctionHandler for TestFunction {
    async fn execute(&self, message: &mut FlowMessage, _input: &Value) -> Result<u16> {
        // mutate the message data
        if let Some(map) = message.data_mut().as_object_mut() {
            map.insert("test_executed".to_string(), json!(true));
        }
        Ok(200)
    }
}

impl Default for TestFunction {
    fn default() -> Self {
        TestFunction
    }
}
