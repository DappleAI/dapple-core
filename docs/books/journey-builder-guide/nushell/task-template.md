# Task Template & Conventions

> **Audience:** Backend Developers · Prompt Engineers

Recommended conventions for `:::nushell` blocks that become Tasks. For how the engine runs them, see [Nushell Execution Model](../flow/nushell-execution.md).

## Task Contract

A task reads its input from `$in` and its last expression must be a record with this structure:

```nushell
{
    payload: <any>,      # The task's output (required)
    signals: { }         # Control-plane metadata (optional)
}
```

The block is evaluated as-is. Do not wrap it in `def main [] { ... }`; `main` is never called and the task fails with a contract violation.

## 1. Inputs

- Read inputs from `$in.bindings.<slot>`, keyed by value-slot name. Bindings hold the operator's answers and the computed outputs of earlier steps and stages.
- An unbound slot is absent: use `?` and `default` for optional inputs.
- Bind `$in` to a variable if you read it more than once.
- Document the slots the task expects in a header comment.

```nushell
# TASK: collect-personal-data
# Reads: $in.bindings.name (required), $in.bindings.email (optional)
let input = $in
let name = ($input.bindings.name? | default "" | str trim)
let email = ($input.bindings.email? | default "")
```

`$in` also carries the dispatch intent, the flattened payloads of earlier tasks and the stage/step `params` at the top level. Prefer `$in.bindings`: it is the stable interface, while top-level keys depend on what ran before.

## 2. Outputs

- Return everything later tasks and computed outputs need in `payload`. It is stored as the attempt's `context_data` and merged into `$in` for later tasks.
- Shape the payload so each computed `:::brief-output` can find its value by `source_path` (`.` for the whole payload, or a JSON pointer such as `/email`).
- Files are not outputs. To produce a PDF, image or audio file, call a command such as `document render` or `imagine`; it stores the asset in the database and returns its UUID, which you put in the payload.

```nushell
{
    payload: { name: $name, email: $email }
    signals: { has_email: ($email | is-not-empty) }
}
```

## 3. Errors

- To fail, raise an error. Any Nushell error fails the attempt; the message is stored as the attempt's `error_detail`.
- Do not catch an error and return a placeholder payload: the attempt is then recorded as `ok` and the step's computed outputs are extracted from it.
- To stop the step because the result must not be trusted, return `signals.unsafe = true` with a `reason`. That attempt ends in the terminal `unsafe` phase and the step is not re-dispatched.

```nushell
if ($name | is-empty) {
    error make { msg: "Missing required input: name" }
}
```

## 4. Idempotency

A retry re-runs the whole step as a new dispatch, so a task must be safe to run again with the same inputs. Avoid side effects that should happen only once.

## 5. Diagnostics

There is no task log file. Put the facts you will want when debugging into `signals`: counts, flags, which branch ran. Signals are stored with the attempt under `context_metadata.signals` and shown by `GET /api/dispatches/{id}/task_attempt`.

```nushell
signals: { items_in: ($rows | length), items_kept: ($kept | length), deduped: true }
```

## Task Skeleton

```nushell
# TASK: collect-personal-data
# Reads: $in.bindings.name (required), $in.bindings.email (optional)
# Returns: { name, email }

let input = $in
let name = ($input.bindings.name? | default "" | str trim)
let email = ($input.bindings.email? | default "" | str trim)

if ($name | is-empty) {
    error make { msg: "Missing required input: name" }
}

{
    payload: { name: $name, email: $email }
    signals: { has_email: ($email | is-not-empty) }
}
```

## Sandbox Rules

- External commands are rejected when the script is validated (at ingest, and again before it runs). Use Nushell built-ins and Dapple's commands (`prompt send`, `document render`, `dataset open`, ...). See [Custom Commands](./custom-commands.md).
- Plugins are not available.
- Changes to `$env` are local to the run and discarded.

## Notes

- Prefer simple, focused scripts: one job per task.
- A line starting with `and` / `or` parses as an external command and is rejected. Wrap multi-line boolean expressions in parentheses.
- **Privacy:** payloads and signals are stored. Do not put secrets in them, and mask PII you do not need downstream.
