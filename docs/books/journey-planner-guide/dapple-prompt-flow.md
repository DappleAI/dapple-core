# Task Execution Runtime

> **Audience:** :wrench: Prompt Engineers
>
> *Product readers can skip this chapter.*

This chapter explains the runtime flow authors can expect when their Tasks, Steps, and Playbooks run under the dapple runtime.

---

## From Guide Directives to Runtime Tasks

When a guide is ingested, `:::nushell` directive blocks become Task entities, and the script body is stored with the task. At dispatch time, the runtime loads the script, checks it against the security policy, and executes it.

For example, this guide directive:

```markdown
:::nushell { name: "collect-data" }
let b = $in.bindings
{ payload: { name: $b.name, email: $b.email }, signals: {} }
:::
```

becomes a Task named `collect-data`. When a Step that lists it runs during a dispatch, the engine runs the script with the journey's state as `$in` and records what it returns.

---

## High-level Flow

```mermaid
flowchart TD
    A[User picks a Playbook] --> B[Create journey]
    B --> C[Operator answers the step's inputs]
    C --> D[Dispatch the step]
    D --> E[Run Task 1]
    E --> F{ok?}
    F --|Yes|> G[Run Task 2 ...]
    F --|No|> X[Step failed or unsafe: nothing bound]
    G --> H[All tasks ok: bind computed outputs]
    H --> I{More steps?}
    I --|Yes|> C
    I --|No|> J[Journey complete]
```

1. **A journey is created** when the user picks a playbook. It is pinned to one guide version.
2. **The operator answers** the inputs a step exposes; each answer is bound to a value slot.
3. **A dispatch runs one or more steps.** A dispatch starts once every operator input its steps expose is bound. Steps that need no operator input (pure-compute steps) are dispatched by the runtime itself once the earlier stages are done.
4. **Each step runs its Tasks in authored order.** Each task's `payload` is passed to the next through `$in`. The step stops at the first failure.
5. **When every task in the step succeeds**, the step's computed outputs are bound from the payload. Later steps and stages read them from `$in.bindings`.

---

## Script Contract

All Nushell Tasks **must** return a record with this structure:

```nushell
{
    payload: <any>,      # Your output data (required)
    signals: { }         # Control signals (optional, defaults to empty)
}
```

### Valid Examples

```nushell
# Minimal valid output
{ payload: "done", signals: {} }

# With data payload
{
    payload: {
        name: "John Doe",
        email: "john@example.com"
    },
    signals: {}
}

# With signals
{
    payload: $result,
    signals: {
        needs_review: true,
        confidence: 0.85
    }
}
```

### Invalid Examples

```nushell
# Missing payload field
{ result: "done" }
# Error: Script must return a record with 'payload' field

# Not a record
"just a string"
# Error: Script must return a record

# signals not a record
{ payload: "ok", signals: ["a", "b"] }
# Error: 'signals' field must be a record
```

### Where the result goes

| Field | Stored as | Used for |
|-------|-----------|----------|
| `payload` | the attempt's `context_data` | merged into `$in` for the next task; source of the step's computed outputs (via `source_path`) once the whole step succeeds |
| `signals` | the attempt's `context_metadata.signals` | diagnostics; `signals.unsafe = true` vetoes the step |

---

## What a Task Receives

A task gets its input as `$in`, a record the runtime builds for each task. Keys are merged in this order, and a later source wins on a key clash:

1. The dispatch's intent keys.
2. The payloads of earlier successful tasks in the journey, including earlier tasks in the same step (their top-level keys).
3. `bindings` — every value-slot binding the journey and its predecessor chain hold, keyed by value-slot name, newest first. Operator answers and computed outputs of earlier steps and stages are both here, whatever order the stages ran in.
4. The stage's and the step's `params`.

Read inputs from `$in.bindings.<slot>`; it is the stable interface. A slot with no binding is absent, so use `$in.bindings.<slot>?` with `default` when it is optional.

The runtime provides nothing else: no input or output files, no working directory to write into, and no environment variables for the script to read. Files a task produces (a PDF, an image, audio) are created by commands such as `document render` and stored as assets, referenced by asset UUID.

---

## Security Policy

The runtime checks every script when a guide is ingested and again before it runs. A script may use:

- Nushell commands that work on values: lists, records and tables, text, numbers, dates, conversions, and data formats such as JSON, CSV, YAML and TOML.
- Every Dapple command.
- Commands the script defines itself with `def`.

`STANDARD_COMMANDS` in `crates/dapple-prompt-flow/src/engine/security.rs` is the full list.

### Not Available

| Operation | Error |
|-----------|-------|
| External commands (`^curl`, `^ls`) | `External commands are not permitted` |
| Files (`open`, `save`, `ls`, `rm`, `path exists`) | `Command 'open' is not allowed by security policy` |
| Redirecting to a file (`o> file`) | `Redirecting output to a file is not permitted` |
| Setting environment variables (`$env.NAME = ...`) | `Environment mutation is not permitted` |
| Network (`http get`, `port`) | `Command 'http get' is not allowed by security policy` |
| System information and background jobs (`sys host`, `ps`, `job spawn`) | `Command 'ps' is not allowed by security policy` |
| Code in other files (`source`, `use`) | `Command 'source' is not allowed by security policy` |
| Command names computed at run time (`%$name`) | `Command 'run-internal' is not allowed by security policy` |

Anything that needs a file, the network or a model goes through a Dapple command. Read an uploaded spreadsheet with `dataset open`, for example.

---

## Custom Commands

The runtime adds Dapple's own commands to standard Nushell. See [Custom Nushell Commands](./custom-nu-commands.md) for detailed documentation of some of them.

| Command | Description |
|---------|-------------|
| `prompt send` | Run a prompt through the conduit |
| `document render` | Render Markdown to PDF and HTML assets |
| `dataset open`, `dataset schema` | Read a dataset binding's rows or schema |
| `binding open` | Resolve an envelope-delivered binding |
| `asset ...` | Work with stored assets |
| `guide search` | Search guide content |
| `imagine`, `synth` | Generate an image; synthesize speech |
| `summarize`, `madlib` | Summarization and masked-word fill via conduit |
| `json-schema` | Infer a JSON Schema from data (local, no backend) |
| `fmt ...`, `md ...`, `text ...`, `fluent ...` | Formatting, Markdown, text and Fluent helpers |

---

## Input/Output Data Flow

### Input

```nushell
# Read bindings (recommended)
let b = $in.bindings
let name = $b.name
let notes = ($b.notes? | default "")

# Read a field from an earlier task in the same step
let draft = $in.draft
```

Bind `$in` (or `$in.bindings`) to a variable once when you read it more than once.

### Output

Tasks produce output only through the return value:

```nushell
let result = ($in.bindings.items | where active)
{
    payload: { items: $result },
    signals: { count: ($result | length) }
}
```

---

## Error Handling

### Script Errors

| Error Type | Cause | Recovery |
|------------|-------|----------|
| `Parse` | Syntax error in script | Fix script syntax |
| `Security` | Blocked command used | Remove disallowed command |
| `Runtime` | Execution error | Check script logic |
| `ContractViolation` | Invalid output format | Return `{ payload, signals }` |

The error message is stored in the attempt's `error_detail`.

### Failing deliberately

To stop a task with a clear message, raise an error:

```nushell
let b = $in.bindings
if ($b.email? | is-empty) {
    error make { msg: "collect-data: missing required binding 'email'" }
}
```

Don't catch an error only to return a normal-looking payload: the step would then count as a success and bind whatever that payload holds. If you catch an error to add context, raise it again with `error make`.

---

## Failure Semantics

### Task Failure

If a task raises an error or breaks the contract:

1. Its attempt ends in the `failed` phase, with the message in `error_detail`.
2. The rest of the step does not run.
3. Nothing rolls back, and the step's computed outputs are not bound.

If a task returns `signals.unsafe = true`, its attempt ends in the terminal `unsafe` phase instead. The step stops the same way, and must not be re-run.

### Retry Behavior

A retry is a new dispatch of the step; the newest binding of each value wins. Errors are classed when they happen:

- **`deterministic`** — parse, security and contract errors, and language or shape errors (a misspelled command, a missing field). Re-running fails the same way, so the runtime does not re-dispatch these. Fix the script, re-ingest, and create a new dispatch.
- **`transient`** — failures inside a command, such as a conduit or network error. The runtime may re-dispatch a pure-compute step that failed this way, a limited number of times.

Design Tasks to be **idempotent**: safe to re-run with the same inputs.

---

## Operator Input Between Steps

There is no pause-and-approve hook inside a step. To put a person in the loop, split the work into steps: a step generates candidates, the next step exposes an operator input to pick or edit them, and a later step uses the answer. The dispatch for a step that exposes an operator input does not start until that input is bound. See [Value-Slot Overlays](./value-slot-overlays.md) for how steps expose inputs and outputs.

---

## Best Practices

### Script Design

1. **Always return the contract** -- `{ payload, signals }`
2. **Read inputs from `$in.bindings`** -- not from files or the environment
3. **Use signals for metadata** -- Don't embed control data in payload
4. **Fail loudly** -- Use `error make` with a message that names the task and the problem
5. **Keep scripts focused** -- One task per script

### Performance

1. **Keep payloads to what downstream needs** -- payloads are stored and merged into later tasks' `$in`
2. **Don't send raw dataset rows to a model** -- aggregate or sample first

### Debugging

1. **Read the attempts** -- `GET /api/dispatches/{id}/task_attempt` shows `status`, `context_data`, `context_metadata.signals` and `error_detail`
2. **Read the prompts** -- `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses` shows what the model saw and said
3. **Return diagnostics in `signals`** -- counts, sizes and branch flags

See [Testing & Debugging](./testing-debugging.md) for more.
