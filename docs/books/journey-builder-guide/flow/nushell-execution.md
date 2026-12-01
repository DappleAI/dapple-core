# Nushell Execution Model

> **Audience:** Backend Developers · Platform Engineers

This chapter explains how the Flow Engine runs a Nushell task: what the script receives, what it must return, and what happens to the result. The code lives in `crates/dapple-prompt-flow/src/dispatch_runner.rs` (`execute_dispatch`), `src/func/nu_handler.rs` (`NuFunction`) and `src/engine/mod.rs` (`StepEngine`).

## Script Contract

A task is the body of a `:::nushell` block. The engine evaluates it with the task's input as `$in`, and the value of the last expression must be a record with this structure:

```nushell
{
    payload: <any>,      # The task's output (required)
    signals: { }         # Control-plane metadata (optional, defaults to {})
}
```

A typical task reads its inputs from `$in.bindings` and returns that record:

```nushell
let name = ($in.bindings.name | str trim)
{
    payload: { greeting: $"Hello, ($name)!" }
    signals: { greeted: true }
}
```

The script is evaluated as a block, not run as a script file. Do not wrap the body in `def main [] { ... }`: defining `main` does not call it, so the block returns nothing and the task fails with a contract violation.

### Valid Examples

```nushell
# Minimal valid output
{ payload: "done", signals: {} }

# signals may be omitted
{ payload: { name: "Ada Lovelace", email: "ada@example.com" } }

# With signals
let draft = ($in.bindings.draft | str trim)
{
    payload: { draft: $draft }
    signals: { needs_review: true, chars: ($draft | str length) }
}
```

### Invalid Examples

These fail the attempt with a `ContractViolation` (from `validate_and_extract_contract`):

```nushell
# Missing payload field
{ result: "done" }
# Contract violation: Script must return a record with 'payload' field

# Not a record
"just a string"
# Contract violation: Script must return a record

# signals not a record
{ payload: "ok", signals: ["a", "b"] }
# Contract violation: 'signals' field must be a record
```

## What Is in `$in`

`execute_dispatch` builds one input object per task and passes it to the script as the pipeline input. Keys are merged in this order, so a later source wins on a key clash:

1. **Dispatch intent** — the keys of the dispatch's `intent` object, at the top level.
2. **Prior task payloads** — the payloads of earlier successful tasks in the journey (earlier dispatches, and earlier tasks in this dispatch, including the same step). Object payloads are flattened into the top level; a non-object payload is stored under `nu_output`.
3. **`$in.bindings`** — every value-slot binding the journey and its predecessor chain hold, keyed by value-slot name, latest wins. This includes operator answers and the computed outputs of earlier steps and stages, in any order. A slot with no binding is absent, so read optional slots with `$in.bindings.slot?` or `default`.
4. **Stage and step `params`** — the keys of the stage's `params`, then the step's.

Read inputs from `$in.bindings.<slot>`. That is the stable interface; the flattened payload keys and intent keys depend on what happened to run earlier.

`$in` can be read only once in a pipeline. If the script reads it more than once, bind it first:

```nushell
let input = $in
let topic = $input.bindings.topic
let tone = ($input.bindings.tone? | default "neutral")
```

Some slot kinds arrive in a special shape:

| Slot kind | `$in.bindings.<slot>` holds | How to read the value |
|-----------|-----------------------------|-----------------------|
| `dataset` | An envelope `{ asset_id, tables, sample? }` | `dataset open $asset_id --wait` (optionally `--table <name>`); `dataset schema $asset_id` for the schema only |
| `json` with `constraints.delivery = "envelope"` | A handle `{ delivery: "envelope", binding_id, value_slot_id, value_kind, cardinality }` | `binding open <binding_id>` |
| `asset` | An asset UUID | Pass it to asset-aware commands |

### Engine Environment

The task's inputs are only in `$in`. The engine sets no input or output paths and no per-task identifiers for the script, and a task has no working directory of its own.

The engine does put one internal record in the task's environment, `DAPPLE_METADATA`, built per task in `execute_dispatch`. It carries `conduit_url`, `api_url`, `prompt_data`, `rag_context`, `attempt_id`, `playbook_task_id`, `dispatch_id` and `task_id`. It exists for the built-in commands: `prompt send`, `document render`, `summarize` and others read it to find the conduit and the current attempt. It is plumbing, not an interface for task authors, and it is not persisted.

## What Happens to the Return Value

| Field | Where it goes |
|-------|---------------|
| `payload` | Stored as the attempt's `context_data`. Merged into `$in` for later tasks. When the whole step succeeds, each computed `:::brief-output` the step exposes is bound from it by `source_path` (`.` or empty = whole payload; otherwise an RFC 6901 JSON pointer such as `/greeting`). |
| `signals` | Stored under the attempt's `context_metadata.signals`. Use it for diagnostics, counts and flags. `signals.unsafe = true` (optionally with `reason`) is the safety veto. |

Internally, `NuFunction` writes the payload to `data.<output_path>` (default `data.nu_output`) and the signals to `metadata.signals`; `execute_dispatch` then unwraps the payload from that key. See [Dataflow Integration](./dataflow-integration.md).

Assets (PDFs, images, audio) are produced by commands such as `document render` and `imagine`. They are stored in the database in chunks and referenced by asset UUID; a task returns the UUID in its payload.

## Error Handling

### Script Errors

`StepEngine` reports four kinds of failure (`NuError` in `engine/mod.rs`):

| Error | Cause | Failure class |
|-------|-------|---------------|
| `Parse` | The script does not parse | `deterministic` |
| `Security` | The script calls an external command | `deterministic` |
| `Runtime` | Any Nushell error while running, including `error make` and a failing built-in command | Depends on the `ShellError` variant |
| `ContractViolation` | The result is not a `{ payload, signals }` record | `deterministic` |

Any of these fails the attempt (`failed` phase). The error text is stored in the failed event's `context_data.error` and surfaces as the attempt's `error_detail`.

Runtime errors are classified by `classify_shell_error`: language and shape errors (type mismatch, missing column, unsupported input and similar) are `deterministic`; everything else, including every error a custom command raises (conduit, network, data fetches) and `error make`, is `transient`. The class is stored as `context_metadata.error_class` on the failed event. The auto-dispatch retry gate does not re-dispatch a step whose failure was deterministic.

### Failing on Purpose

To fail a task, raise an error:

```nushell
let name = ($in.bindings.name? | default "" | str trim)
if ($name | is-empty) {
    error make { msg: "name is required" }
}
{ payload: { greeting: $"Hello, ($name)!" } }
```

Do not catch an error and return `{ payload: null, signals: { error: true } }`. That attempt is recorded as `ok`, the step counts as successful, and its computed outputs are extracted from the empty payload. Let the error propagate, or raise one with `error make`.

## Failure Semantics

A Step is an ordered set of Tasks executed as one **fail-together** unit (a coherence and retry boundary, not a database transaction — nothing rolls back; task attempts, payloads, and assets are always recorded as history). The Tasks of a Step run sequentially in authored order.

### Task Failure

If a Task raises an error or violates the contract:

1. The attempt is recorded as `failed`, with the error text and `error_class`
2. The Step **stops on this first failure** — later Tasks in the Step do **not** run (it is not log-and-continue)
3. The Step's computed outputs are **not** published (outputs publish once, together, only when the whole Step coheres)

### Unsafe Veto

A Task may **veto** the Step by returning `signals.unsafe = true`. Its attempt ends in the terminal `unsafe` phase, the Step stops, and nothing is published. Unlike an ordinary `failed`, an `unsafe` Step must not be re-dispatched.

### Retry Behavior

Retry is **a new dispatch of the whole Step** (latest-wins across dispatches), not per-Task retry. Because the Step re-runs from the start, design Tasks to be:

- **Idempotent** — Safe to re-run with the same inputs
- **Self-contained** — Everything later Tasks or computed outputs need is in the payload

### Long-running Tasks

A task runs to completion inside the flow service; there is no progress channel. The attempt stays in the `running` phase until the script returns or fails. If the flow service restarts mid-task, the startup sweep (`fail_orphaned_attempts`) marks the stranded `running` attempts it owned as failed.
