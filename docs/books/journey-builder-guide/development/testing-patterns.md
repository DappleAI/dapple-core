# Testing Patterns

> **Audience:** Backend Developers · Platform Engineers

Testing strategies for guide tasks, the flow engine, and the API. A task is a Nushell block that reads `$in` and returns `{ payload, signals }`, so testing it means feeding it an input and checking the record it returns.

## Testing Guide Tasks

### 1. Validate the Guide

```bash
cargo run -p dapple-prompt-api --bin guide-validate -- path/to/guide
```

`guide-validate` runs the same parse → plan → validate pipeline as ingest, with no database. It parses every task script with the embedded Nushell parser and rejects external commands, so it catches problems a system `nu` does not (for example a command name the engine does not have, or a line beginning with `and` that parses as an external call). Exit code 0 means ingest would accept the guide.

### 2. Run Pure-Nushell Logic in a System `nu`

Save the task's block body as `task.nu` and write the `$in` you want it to see as JSON:

```json
{ "bindings": { "name": "Ada" } }
```

Then run it with that input:

```nushell
open fixture.json | do { source task.nu }
# => { payload: { greeting: "Hello, Ada!" }, signals: { greeted: true } }
```

Check the result has a `payload` field and that `signals`, if present, is a record — the same contract the engine enforces. Use fixtures for the edge cases: a missing optional slot, an empty list, a value of the wrong type. A script that raises an error here will fail the attempt in the engine too.

This only works for scripts that use standard Nushell commands. Dapple's built-in commands (`prompt send`, `document render`, `dataset open`, `binding open`, ...) exist only inside the engine. For tasks that call them, test end to end (below), or split the pure transformation into its own task and test that one locally.

Use the same `nu` version as the engine (the `nu-*` crates in `crates/dapple-prompt-flow/Cargo.toml`), and run `guide-validate` as well: the embedded parser is the one that decides.

### 3. Chain Tasks in a Step

Later tasks in a step see earlier tasks' object payloads merged into the top level of `$in`. To mimic that, merge the first task's payload into the input of the second:

```nushell
let input = (open fixture.json)
let first = ($input | do { source task1.nu })
$input | merge $first.payload | do { source task2.nu }
```

This covers the common case. The engine also merges the dispatch intent, the payloads of earlier dispatches and the stage/step `params`; see [Nushell Execution Model](../flow/nushell-execution.md#what-is-in-in).

### 4. End to End

Ingest the guide, create a journey, bind its slots, create a dispatch, then read `GET /api/dispatches/{id}/task_attempt`. `examples/README.md` walks through this one call at a time, and `examples/run-hello-dapple.sh` runs the whole sequence against a local stack. For what to look at when something fails, see [Debugging](./debugging.md).

## Testing the Engine (Rust)

### StepEngine Unit Tests

`crates/dapple-prompt-flow/src/engine/mod.rs` tests `StepEngine` directly, with no database:

```rust
#[test]
fn test_simple_script_execution() {
    let mut engine = StepEngine::new();
    let script = "{ payload: 'hello', signals: {} }";
    let input = serde_json::json!({});

    let output = engine.execute_script(script, &input, None).unwrap();
    assert_eq!(output.payload, serde_json::json!("hello"));
}
```

The same module pins the failure classes (`missing_column_is_deterministic`, `generic_error_is_transient`, ...) and the security walk (external calls nested in closures and subexpressions are rejected). Add a test there when you change parsing, the security policy, or `classify_shell_error`.

### Handler Tests

`crates/dapple-prompt-flow/tests/handler_unit.rs` runs `NuFunction` through a `FlowEngine` built from one-task workflow JSON, with no database. Use it for the handler contract: where the payload and signals are written, and the `NU_DETERMINISTIC_ERROR` / `NU_TRANSIENT_ERROR` error codes.

### Dispatch Integration Tests

`crates/dapple-prompt-flow/tests/dispatch_nushell_pipeline_integration.rs` runs real dispatches through `execute_dispatch` against PostgreSQL. The tests are `#[tokio::test]` functions that connect with `DbPool::connect()` and return early (skipping) when no database is reachable. The helper `run_single_step_with_scripts` builds a one-step playbook from a list of scripts and runs it:

```rust
#[tokio::test]
async fn execute_dispatch_stops_step_on_task_failure()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let ok_script = r#"{ payload: { n: 1 }, signals: {} }"#;
    let fail_script = r#"error make { msg: "intentional task failure" }"#;
    let scripts = [ok_script, fail_script, ok_script];
    let Some((pool, dispatch)) = run_single_step_with_scripts("failstop", &scripts).await? else {
        return Ok(());
    };

    let attempts = select_task_attempts_by_dispatch_id(&pool, dispatch.id).await?;
    assert_eq!(attempts.len(), 2, "the third task must not run");
    Ok(())
}
```

These tests cover context accumulation between tasks and across dispatches, fail-together, the `unsafe` veto, and the guard against running one dispatch twice. Run them with:

```bash
cargo test -p dapple-prompt-flow
```

## API Integration Tests

Tests in `crates/dapple-prompt-api/tests/` use two styles:

- **`#[sqlx::test(migrations = "./../dapple-data/migrations")]`** — each test gets a fresh, migrated database as its `pool` argument. Use it for data-layer and handler behavior that needs isolation.
- **`spawn_app()`** (in `tests/consumer/mod.rs`) — starts the API in-process and returns its base URL, for HTTP-level tests. `guide_ingest_test.rs` uses it for ingest and for end-to-end dispatch checks such as `test_execute_dispatch_produces_computed_output_and_flips_done`, which ingests a guide, runs a dispatch through the real runner, and asserts the computed output is bound and `/steps` and `/stages` report `done`.

`user_lifecycle.rs` is the lifecycle harness (`harness = false`): trials create objects through the API and register them in a `ScenarioContext` so later trials can use them. See `crates/dapple-prompt-api/tests/README.md`.

```bash
# All API tests (needs DAPPLE_PROMPT_DATABASE_URL)
cargo test -p dapple-prompt-api

# The lifecycle harness only
cargo test --test user-lifecycle -p dapple-prompt-api
```

## SDK-Based Testing

The `dapple-sdk` crate provides a typed client. To validate a guide against a running API without materializing it, ingest with `dry_run` (requires the SDK's `tarball` feature):

```rust
use dapple_sdk::{DappleClient, IngestParams};

let client = DappleClient::with_api_token("http://localhost:8001", "dpl_test_token");

let response = client
    .guides()
    .ingest_from_dir(
        std::path::Path::new("./examples/guides/hello-dapple"),
        IngestParams { dry_run: true, ..Default::default() },
    )
    .await?;
```

## Pre-Release Checklist

Before publishing a guide:

- [ ] **`guide-validate` passes**
- [ ] **Fixtures included** — An example `$in` (JSON) for each task with pure-Nushell logic
- [ ] **Edge cases tested** — Missing optional slots, empty lists, wrong types
- [ ] **Errors fail loudly** — Bad input raises an error instead of returning a placeholder payload
- [ ] **Computed outputs resolve** — Each computed output's `source_path` exists in the step's payload
- [ ] **Privacy/PII review completed** — Mask sensitive data in fixtures and examples
- [ ] **Idempotency verified** — Tasks can be safely re-run
- [ ] **End-to-end run passes** — A dispatch completes and `/steps` reports the expected slots bound

## Testing Best Practices

- **Seed principals** explicitly in tests via `dapple_data::query::*::insert_*`
- **Use ScenarioContext** to track batches in the lifecycle harness
- **Preserve ordering** — verify POST response order matches GET order
- **Wait for dependencies** — poll ScenarioContext, don't sleep
- **Assert on the database** — for repair or backfill code paths, corrupt the state first, then verify it was restored with SQL; a response flag is not evidence

## Common Issues

| Symptom | Likely Cause | Fix |
|---------|--------------|-----|
| `Contract violation: Script must return a record` | Body wrapped in `def main`, or the block ends with `print` / an assignment | End the block with `{ payload: ..., signals: ... }` |
| Works in system `nu`, fails at ingest | The embedded parser is stricter, or the command does not exist in the engine | Run `guide-validate` |
| `External commands are not permitted` | A line begins with `and` / `or`, or calls a binary | Wrap multi-line booleans in parentheses; use built-ins |
| A task can't see an input | The slot is unbound (producer didn't run or couldn't extract it) | Check `/steps` and the producer's `context_metadata.computed_outputs` |
| Step succeeds but output is empty | An error was caught and a placeholder payload returned | Let the error propagate |
