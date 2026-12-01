# Debugging

> **Audience:** Backend Developers · Platform Engineers

Debugging techniques for Tasks, Playbooks, and the runtime. A task writes nothing to disk; everything about a run is recorded in the database and read back through the API, plus the service logs.

## Where a Run Is Recorded

All endpoints below are on the internal API (`dapple-prompt-api`).

| Endpoint | What it tells you |
|----------|-------------------|
| `GET /api/dispatches/{id}` | The dispatch: its stages, steps and tasks |
| `GET /api/dispatches/{id}/task_attempt` | Every task attempt: `status` (`queued`, `running`, `ok`, `failed`, `canceled`, `unsafe`), `context_data` (the payload), `context_metadata` (`signals`, and on failure `error_class`), `error_detail` (the failure message) |
| `GET /api/dispatches/{id}/task_attempt/{attempt_id}` | One attempt |
| `GET /api/dispatches/{id}/task_attempt/{attempt_id}/events` | The attempt's event history (`running`, then `ok` / `failed` / `unsafe`), each with its own `context_data` and `context_metadata` |
| `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses` | Every `prompt send` the attempt made: the full rendered `request_messages`, `response_content`, token counts, latency, `finish_reason` |
| `GET /api/dispatches/{id}/prompt_responses` | The same, for the whole dispatch |
| `GET /api/journeys/{id}/steps` | Per step: `done`, and each exposed slot with `bound` and `producer` (`operator` or `computed`) |
| `GET /api/journeys/{id}/stages` | Per stage: `done` |

On the external API, `GET /api/dispatches/{id}/task_attempts` returns the same attempts with `signals` and `computed_outputs` projected out of `context_metadata`, and without the rest of it.

## Reading a Failed Attempt

1. Find the attempt with `status: "failed"` in `/task_attempt`.
2. Read `error_detail`. It contains the engine's error text, which names the kind of failure: `Parse error`, `Security error` (an external command, with its name and line), `Runtime error` (any Nushell error, including `error make` and a failing built-in command) or `Contract violation` (the script did not return `{ payload, signals }`).
3. Check `context_metadata.error_class`. `deterministic` means the script is wrong for this input and the runtime will not auto-redispatch it: fix the script, re-ingest the guide, then create a new dispatch. `transient` means a command or network failure; a pure-compute step is re-dispatched automatically up to its retry cap.
4. If the attempt is `unsafe`, a task returned `signals.unsafe = true`; its `reason` is in `context_metadata.signals`. Do not re-dispatch it.

## Diagnostics From a Task: Use `signals`

A task has no log file. Put what you need to see later into `signals`; it is stored with the attempt and shown by `/task_attempt`:

```nushell
let input = $in
let rows = ($input.bindings.items? | default [])
let kept = ($rows | where {|r| ($r.score? | default 0) > 0.5 })
{
    payload: { items: $kept }
    signals: { items_in: ($rows | length), items_kept: ($kept | length) }
}
```

`print` writes to the stdout of the process running the dispatch, unstructured and interleaved with other work. Prefer `signals`.

## Debug LLM Prompts

You do not need to save prompts yourself. Each `prompt send` call is stored as a prompt response. `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses` returns the complete `request_messages` the conduit sent (platform frame, guide frame, dispatch context, reference context, template messages and the user message), the `response_content`, and `input_tokens`, `output_tokens`, `latency_ms` and `finish_reason`.

If the model did not see a binding you expected, check whether the task's stage → step → task overlay cascade has overlays: if it does, only overlay-exposed slots reach the conduit's `## Bindings` section. See [Overlay System](../conduit/overlay-system.md).

## Service Logs

Dispatches run in the flow service (`dapple-prompt-flow`) when the API is configured with its URL; otherwise the API process runs them in-process. Turn up logging on whichever runs them:

```bash
# Everything at debug
export RUST_LOG=debug

# Just the flow engine
export RUST_LOG=dapple_prompt_flow=debug

# SQL queries
export RUST_LOG=sqlx::query=info
```

Useful flow log lines:

| Message | Level | What it shows |
|---------|-------|---------------|
| `Journey context seeded` | info | How many prior task payloads and bindings were seeded, and the top-level keys |
| `execute_dispatch: task $in keys before execution` | debug | The exact keys the task received in `$in` |
| `NuFunction: script execution failed` | error | The engine error and the first 100 characters of the script |
| `Binding row has no typed value; omitting slot from $in.bindings` | warn | A binding exists but carries no value, so the task saw the slot as unbound |
| `execute_dispatch: failed to produce computed-output bindings` | warn | The step succeeded but its computed outputs could not be bound |

## Checking a Script Before Ingest

```bash
cargo run -p dapple-prompt-api --bin guide-validate -- path/to/guide
```

This runs the same parse, plan and validation pipeline as ingest, including parsing every task script with the embedded Nushell parser and rejecting external commands. Exit code 0 means ingest would accept the guide. It catches mistakes a system `nu` misses, such as a command the embedded engine does not have.

## Database Debugging

### Check Constraints

```sql
-- List all constraints on a table
SELECT conname, pg_get_constraintdef(oid)
FROM pg_constraint
WHERE conrelid = 'web.journeys'::regclass;
```

### Inspect Attempts Directly

```sql
-- Event history of a dispatch's attempts, newest first
SELECT a.id AS attempt_id, e.phase_code, e.context_data, e.context_metadata
FROM rev.dispatch_task_attempts a
JOIN rev.dispatch_task_attempt_events e ON e.attempt_id = a.id
JOIN rev.dispatch_steps s ON s.id = a.dispatch_step_id
JOIN rev.dispatch_stages st ON st.id = s.dispatch_stage_id
WHERE st.dispatch_id = '<dispatch-id>'
ORDER BY e.id DESC;
```

## Common Debug Scenarios

### "Contract violation: Script must return a record"

The last expression of the block is not a record. Common causes: the body is wrapped in `def main [] { ... }` (never called), or the script ends with a `print` or an assignment. End the block with `{ payload: ..., signals: ... }`.

### "Task can't see an input"

Look at `execute_dispatch: task $in keys before execution` (debug log) and `/api/journeys/{id}/steps`. If the slot is not `bound`, the producer never wrote it: check whether the producing step cohered and what its final `ok` event's `context_metadata.computed_outputs` says (`produced`, `source_path_missing`, `type_mismatch`, `unsupported_kind`).

### "External commands are not permitted: `and` on line N"

A line starts with `and` or `or`, so Nushell parsed it as an external command. Wrap the multi-line boolean in parentheses.

### "Conduit request fails"

The attempt's `error_detail` carries the command's error. Check that the conduit is running and reachable at the flow service's `DAPPLE_PROMPT_CONDUIT_URL`, that the prompt name is bound to the task, and, for `madlib` / `summarize`, that the conduit has `MLM_ENABLED` / `SUMMARIZATION_ENABLED` set.

### "SQLx compile error"

```bash
# Delete cache and regenerate (preferred: `dapple sqlx prepare`)
rm -rf .sqlx/
cargo sqlx prepare --workspace -- --all-targets
```

## Debugging Tips

1. **Start simple** — Test with minimal input first
2. **Validate first** — Run `guide-validate` before ingesting
3. **Read the attempt** — `error_detail`, `error_class` and `signals` usually explain a failure
4. **Read the prompt** — `prompt_responses` shows exactly what the model received
5. **Check bindings** — `/steps` shows which slots are bound and who produces them
6. **Isolate failures** — Test pure-Nushell logic outside the engine; see [Testing Patterns](./testing-patterns.md)
