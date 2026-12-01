# Dataflow Integration

> **Audience:** Backend Developers · Platform Engineers

The Flow Engine runs each Nushell task through a small `dataflow-rs` workflow. This chapter describes that bridge and how data moves from one task to the next.

> **Runtime reality:** The live in-process path (`execute_dispatch`) builds a **one-task workflow per task** and runs a Step's Tasks **sequentially in authored (`step_tasks.ord`) order**, stopping on the first failure. It does not use `dataflow-rs` to schedule tasks against each other: passing data between tasks is done by `execute_dispatch` itself. The directive machinery (`run_dispatch_from_dto`, `DirectiveRunner`) that evaluates stage/step directives is currently exercised only by tests, not the live path.

## The Bridge (`func/host.rs`)

`dataflow-rs` 4 handlers read and write a context through a typed API. `func/host.rs` adapts that to the crate's JSON-shaped handlers:

| Type | Role |
|------|------|
| `AsyncFunctionHandler` | The crate's handler trait: `execute(&self, message: &mut FlowMessage, input: &Value) -> Result<u16>` |
| `FlowMessage` | A message's `payload` plus its three context roots, `data`, `metadata` and `temp_data`, as JSON |
| `HostFunction` | The `dataflow_rs::Function` that snapshots the roots into a `FlowMessage`, calls the handler, and writes the roots back. Writes made before an `Err` are dropped |
| `FlowEngine` | Builds an engine from workflow JSON and a `HandlerMap`, and runs a `FlowMessage` through it (`process_message`) |

`Step::engine_with_functions` (in `lib.rs`) is the usual way to build a `FlowEngine`.

## Context Roots

| Root | Contents in the live path | Persisted |
|------|---------------------------|-----------|
| `data` | The task's input (becomes `$in`), and the task's payload after it runs | The payload is stored as the attempt's `context_data` |
| `metadata` | Per-task runtime metadata (conduit URL, prompt data, RAG context, attempt and dispatch ids) and, after the run, `signals` | Only `signals` (plus `error_class` / `computed_outputs` added by the runner) is stored in `context_metadata` |
| `temp_data` | Unused by the Nushell handler | No |

## How a Task Runs

For each task, `execute_dispatch`:

1. Builds a workflow with one task whose `function` is the task entity's `function` (`"nushell"`) and whose `input` is the task's `function_input` (`script`, and optionally `input_path` / `output_path`).
2. Registers `NuFunction` under the name `"nushell"`. Tasks with any other `function` are skipped.
3. Creates a `FlowMessage` whose `metadata` is the per-task runtime record, and fills `data` with the accumulated journey context (see below).
4. Calls `process_message`. `NuFunction`:
   - reads its input from `data` (the whole object, or `data.<key>` if `input_path` is set),
   - runs the script through `StepEngine::execute_script`, passing `metadata` (which the engine exposes to built-in commands as `DAPPLE_METADATA`),
   - writes the payload to `data.<output_path>` (default `data.nu_output`) and merges `signals` into `metadata.signals`,
   - on failure returns an error whose code is `NU_DETERMINISTIC_ERROR` or `NU_TRANSIENT_ERROR`.
5. Reads the payload back from `data.<output_path>` and records the attempt event.

## Passing Data Between Tasks

There are no files and no paths. Data moves through the `data` root that `execute_dispatch` builds for each task:

1. The dispatch's `intent` keys.
2. The payloads of earlier successful tasks in the journey — earlier dispatches, and earlier tasks in this dispatch, including the same step. Object payloads are flattened into the top level; a non-object payload stays under `nu_output`.
3. `bindings` — every value-slot binding in the journey chain, keyed by slot name, latest wins.
4. The stage's `params`, then the step's `params`.

So a second task in a step can read the first task's payload directly:

```nushell
# Task 1
let topic = ($in.bindings.topic | str trim)
{ payload: { outline: [$"Intro to ($topic)", "Details", "Summary"] } }
```

```nushell
# Task 2 (same step, runs after task 1)
let input = $in
let sections = ($input.outline | each {|s| $"## ($s)"} | str join "\n\n")
{ payload: { draft: $sections } }
```

For values that must survive across steps and stages, expose a computed `:::brief-output` and read it from `$in.bindings` instead: bindings are the stable interface, while flattened payload keys can be overwritten by any later task that returns the same key.

## Producing Bindings

When every task in a step succeeds (and none returns `signals.unsafe = true`), `execute_dispatch` calls `produce_computed_output_bindings` once for the step. For each computed `:::brief-output` the step exposes, it extracts a value from the step's merged payload by `source_path` and writes a binding. The per-output results (`produced`, `source_path_missing`, `type_mismatch`, `unsupported_kind`) are stored in the final `ok` event's `context_metadata.computed_outputs`.

## With Conduit

Tasks reach the conduit through built-in commands such as `prompt send`. The command reads `DAPPLE_METADATA` from its environment for `conduit_url` (falling back to the flow service's `DAPPLE_PROMPT_CONDUIT_URL`), `prompt_data` (the prompts bound to the task), `attempt_id`, `dispatch_id` and `task_id`, then calls the conduit's `/prompt` endpoint.

## Error Handling

In the live runtime a Step's Tasks **fail together**:

1. **Task failure** — Marks the task attempt as failed and **stops the Step on the first failure** (later Tasks do not run — not log-and-continue)
2. **Computed outputs** — Not published for a failed (or vetoed) Step; they publish once, together, only when the whole Step coheres
3. **Unsafe veto** — A Task returning `signals.unsafe = true` ends its attempt in the terminal `unsafe` phase (do-not-refire, non-retryable), distinct from a retryable `failed`
4. **Recovery** — Retry means **a new dispatch of the whole Step** (latest-wins), not per-Task retry

## Authoring

A Step groups one or more Tasks that run sequentially in authored order; there is no per-Task "warn and continue" option. Authors write a step's tasks as nested `:::nushell` children and/or a `tasks: [...]` attribute that references shared task blocks. See the journey-planner guide for the directive syntax.
