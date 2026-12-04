//! Run the hello-dapple guide end to end with the SDK.
//!
//! The Rust counterpart of `examples/run-hello-dapple.sh`: it ingests the
//! guide, starts a journey, answers the one question the playbook asks,
//! waits for the task to run and prints the greeting it produced.
//!
//! ```text
//! export DAPPLE_TOKEN=$(dapple-admin create-token --email me@example.com)
//! cargo run -p dapple-sdk --example hello_dapple --features tarball -- Ada
//! ```
//!
//! Configuration (environment):
//! - `DAPPLE_API_URL`: the API's base URL (default `http://localhost:8001`)
//! - `DAPPLE_TOKEN`: a `dpl_` API token
//! - `GUIDE_DIR`: the guide to run (default `examples/guides/hello-dapple`)

// ANCHOR: all
use dapple_sdk::{
    CreateBindingTextItemSchema, CreateDispatchIntentBindingSchema, CreateDispatchSchema,
    CreateDispatchStepSchema, CreateDispatchTaskSchema, CreateJourneySchema, DappleClient,
    IngestParams, UpsertOutcome,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

type Error = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> Result<(), Error> {
    let api_url =
        std::env::var("DAPPLE_API_URL").unwrap_or_else(|_| "http://localhost:8001".into());
    let token = std::env::var("DAPPLE_TOKEN").map_err(|_| "set DAPPLE_TOKEN to a dpl_ token")?;
    let guide_dir = std::env::var("GUIDE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/guides/hello-dapple")
        });
    let name = std::env::args().nth(1).unwrap_or_else(|| "Ada".into());

    let client = DappleClient::with_api_token(&api_url, &token);

    // ANCHOR: ingest
    // 1. Ingest the guide. upsert_from_dir creates it the first time and adds
    //    a new version (or refreshes the same one) after that.
    let outcome = client
        .guides()
        .upsert_from_dir(&guide_dir, IngestParams::default())
        .await?;
    let guide_id = match &outcome {
        UpsertOutcome::Created(r) => uuid_at(&r.extra, "/guide/id")?,
        // Unchanged content is refreshed in place ({guide_id}); changed content
        // becomes a new version ({guide: {id}}).
        UpsertOutcome::Updated(r) => {
            uuid_at(&r.extra, "/guide_id").or_else(|_| uuid_at(&r.extra, "/guide/id"))?
        }
    };
    let guide = client.guides().get(guide_id).await?;
    let playbook_id = guide
        .playbooks
        .first()
        .ok_or("the guide has no playbook")?
        .playbook_id;
    println!("== guide {guide_id} (playbook {playbook_id})");
    // ANCHOR_END: ingest

    // ANCHOR: journey
    // 2. Start a journey on exactly that guide version and playbook.
    let journey = client
        .journeys()
        .create(vec![CreateJourneySchema {
            name: "My first journey".into(),
            guide_id,
            playbook_id,
            brief_pack_ids: vec![],
            inference_profile_ids: vec![],
            predecessor_journey_id: None,
            fork_stage_id: None,
        }])
        .await?
        .remove(0);
    println!("== journey {}", journey.id);

    // 3. Ask the journey which step is waiting, which slots it exposes and
    //    which tasks it runs.
    let steps = client.journeys().steps(journey.id).await?;
    let step = steps.first().ok_or("the playbook has no steps")?;
    let slot_id = |slot: &str| {
        step.exposed_slots
            .iter()
            .find(|s| s.name == slot)
            .and_then(|s| s.value_slot_id)
            .ok_or_else(|| format!("the step does not expose `{slot}`"))
    };
    let name_slot = slot_id("name")?;
    let greeting_slot = slot_id("greeting")?;
    // ANCHOR_END: journey

    // ANCHOR: dispatch
    // 4. Create a dispatch for the step. It waits until its inputs are bound.
    let dispatch = client
        .dispatches()
        .create(vec![CreateDispatchSchema {
            journey_id: journey.id,
            intent: json!({}),
            steps: vec![CreateDispatchStepSchema {
                stage_step_id: step.stage_step_id,
                params: json!({}),
                tasks: step
                    .tasks
                    .iter()
                    .map(|t| CreateDispatchTaskSchema {
                        step_task_id: t.step_task_id,
                    })
                    .collect(),
            }],
        }])
        .await?
        .remove(0);

    // 5. Answer the question. Binding the last input starts the dispatch.
    client
        .dispatch_intent_bindings()
        .create(vec![CreateDispatchIntentBindingSchema {
            dispatch_id: dispatch.id,
            value_slot_id: name_slot,
            text_items: vec![CreateBindingTextItemSchema {
                value: name.clone(),
            }],
            int_items: vec![],
            number_items: vec![],
            bool_items: vec![],
            json_items: vec![],
            asset_items: vec![],
            value_meta: vec![],
        }])
        .await?;
    println!("== dispatch {} (bound name = {name})", dispatch.id);
    // ANCHOR_END: dispatch

    // ANCHOR: result
    // 6. Wait for the task attempt to finish.
    let mut attempt = None;
    for _ in 0..30 {
        let last = client
            .dispatches()
            .task_attempts(dispatch.id)
            .await?
            .into_iter()
            .last();
        let finished = last
            .as_ref()
            .is_some_and(|a| matches!(a.status.as_str(), "ok" | "failed" | "unsafe" | "canceled"));
        if finished {
            attempt = last;
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let attempt = attempt.ok_or("the task did not finish within 30 seconds")?;
    if attempt.status != "ok" {
        let detail = attempt.error_detail.unwrap_or_default();
        return Err(format!("the task ended `{}`: {detail}", attempt.status).into());
    }
    println!("== payload {}", attempt.context_data);

    // 7. Read the computed output the step bound.
    let bindings = client.journeys().bindings(journey.id).await?;
    let greeting = bindings
        .bindings
        .iter()
        .find(|b| b.value_slot_id == greeting_slot)
        .and_then(|b| b.text_value.clone())
        .ok_or("the greeting was not bound")?;
    println!("== greeting: {greeting}");
    // ANCHOR_END: result
    Ok(())
}

/// Read a UUID at a JSON pointer in an ingest response.
fn uuid_at(value: &Value, pointer: &str) -> Result<Uuid, Error> {
    let raw = value
        .pointer(pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("ingest response has no `{pointer}`"))?;
    Ok(raw.parse()?)
}
// ANCHOR_END: all
