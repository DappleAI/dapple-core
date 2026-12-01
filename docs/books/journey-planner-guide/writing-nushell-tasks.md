# Writing Nushell Tasks

> **Audience:** :wrench: Prompt Engineers · :robot: Agents

Recommended conventions for scripts that become Tasks.

In the guide authoring workflow, Nushell tasks are defined as inline `:::nushell` blocks within guide chapters. The content of a `:::nushell` block becomes the script body that the workflow engine executes. This chapter covers the contract and best practices for writing these scripts.

---

## 1. The `{ payload, signals }` Contract

Every Nushell script executed by the workflow engine **must** return a record with two keys:

- `payload` — The task output (any JSON-serializable value)
- `signals` — Control-plane metadata (a record)

```nushell
let name = ($in.bindings.name | str trim)
{
    payload: { greeting: $"Hello, ($name)!" }    # the task's output
    signals: { greeted: true }                   # control-plane metadata
}
```

This contract is enforced by the `StepEngine`. A script that returns anything else (not a record, no `payload` field, or `signals` that is not a record) fails with a contract violation.

What happens to the return value:

- **`payload`** is stored as the task attempt's `context_data`, merged into `$in` for the next task in the step, and, once the whole step succeeds, used to fill the step's computed `:::brief-output`s (via their `source_path`).
- **`signals`** is stored under the attempt's `context_metadata.signals`. Use it for diagnostics, counts and flags. `signals.unsafe = true` (optionally with a `reason`) vetoes the step: the attempt ends in the terminal `unsafe` phase and the step must not be re-run.

## 2. Inputs

A task reads everything from `$in`. Read its inputs from **`$in.bindings`**: every value the journey has bound so far, keyed by value-slot name. That includes the operator's answers and the computed outputs of earlier steps and stages, whatever order they ran in. This is the stable interface.

```nushell
# TASK: collect-personal-data
# Reads: $in.bindings.name, $in.bindings.email, $in.bindings.work_history (optional)
let b = $in.bindings
let name = ($b.name | str trim)
let history = ($b.work_history? | default "")
```

A slot with no binding is simply absent from `$in.bindings`, so read optional slots with `?` and `default`.

`$in` also carries a few other keys, merged in this order (a later source wins on a key clash): the dispatch's intent, the payloads of earlier successful tasks in the journey (including earlier tasks in the same step), `bindings`, and the stage's and step's `params`. Prefer `$in.bindings` unless you specifically need one of the others.

Some slot kinds arrive as a handle rather than a value:

| Slot | `$in.bindings.<slot>` holds | Read the value with |
|------|-----------------------------|---------------------|
| `dataset` | an envelope `{ asset_id, tables, sample? }` | `dataset open $asset_id --wait` (rows), `dataset schema $asset_id` (columns) |
| `json` with `constraints.delivery = "envelope"` | a handle `{ delivery: "envelope", binding_id, ... }` | `binding open $binding_id` |
| `asset` | an asset UUID | the `asset` commands |

Tasks run in a sandbox. They cannot run external commands (`^curl`, `^pandoc`), change `$env`, or manage plugins; scripts that try are rejected when they are parsed. There is no input file, output directory or environment variable to read. To call a model, render a document or open a dataset, use Dapple's built-in commands, such as `prompt send`, `document render` and `dataset open`.

## 3. Errors

Any Nushell error fails the task attempt: a failing command, a missing field, or an error you raise yourself. The attempt ends in the `failed` phase, the error text is stored in its `error_detail`, and the rest of the step does not run. To fail on purpose with a clear message, use `error make`:

```nushell
let email = ($in.bindings.email? | default "")
if ($email | is-empty) {
    error make { msg: "collect-personal-data: missing required binding 'email'" }
}
```

A failed step can be retried by creating a new dispatch for it. Language and shape errors (a misspelled command, reading a field that isn't there) are classed as `deterministic`: re-running the same script fails the same way, so the runtime does not re-dispatch them automatically. Fix the script, re-ingest the guide, and create a new dispatch.

An error you raise with `error make` is classed as `transient`, like a failed network call, so a step the runtime dispatches on its own (one with no operator input) is retried automatically, up to three dispatches. If retrying can't help, because the result itself is unacceptable, return `signals: { unsafe: true, reason: "..." }` instead: that ends the step in the `unsafe` phase and it is never re-dispatched.

## 4. Idempotency

- Tasks should be safe to re-run: a retry re-runs the whole step.
- Nothing rolls back. Every attempt, its payload and any assets it produced are kept as history, and the newest binding of each value wins. Don't rely on side effects of an earlier attempt.

## 5. Diagnostics

Put what you would want to see when debugging into `signals`: counts, which branch ran, sizes, flags. Signals are stored on every attempt and can be read through `GET /api/dispatches/{id}/task_attempt`.

```nushell
let all = $in.bindings.suppliers
let rows = ($all | where active)
{
    payload: { suppliers: $rows }
    signals: { input_count: ($all | length), kept: ($rows | length) }
}
```

Every `prompt send` call is also recorded, with the full rendered messages and the response, under `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses`. See [Testing & Debugging](./testing-debugging.md).

## 6. Tasks that feed or consume keep-N picks

A **keep-N** (`cardinality: "multi"`) pick lets the operator curate a *subset* of generated candidates. Two task roles touch it. See [Value-Slot Overlays → Multi-select picks](./value-slot-overlays.md#multi-select-picks-keep-n--curate-a-subset) for the full authoring recipe; this is the task contract.

**Generate task → candidate source.** A task that produces the choice tiles must return them under a key your computed `:::brief-output { source_path: "/choices" }` extracts. The canonical shape is a `choices` array of `{ label, description, value }`:

```nushell
# TASK: extract-suppliers  — feeds the `supplier_candidates` (kind:json) slot
let drafts = ($in.bindings.supplier_notes | prompt send "extract-suppliers" | from json)
{
    payload: {
        choices: ($drafts | each {|d| { label: $d.name, description: $d.why, value: $d.name } })
    },
    signals: { extracted: ($drafts | length) }
}
```

The operator sees `label`/`description` on the tiles and the chosen `value`s become the binding items, so `value` must match the **pick** slot's `kind` (text option → `kind: "text"`).

**Refine task ← the kept subset.** The consuming task of a `multi` slot receives the kept items as an **array** under `$in.bindings.<slot>` (a `single` slot delivers a scalar — unchanged):

```nushell
# TASK: provision-suppliers — kept_suppliers is cardinality:"multi"
let kept = $in.bindings.kept_suppliers      # => ["Recheio", "talho do João"]
let rows = ($kept | each {|name| { supplier: $name, status: "pending" } })
{ payload: { provisioned: $rows }, signals: { count: ($kept | length) } }
```

**Computed multi-output (no operator).** A task can also fan out *without* a curation beat: a `:::brief-output { source: "computed" }` whose `source_path` yields an **array** into a `multi` slot binds one item per element. Same payload shape — just point `source_path` at the array your task emits.

---

## Inline `:::nushell` Blocks

In guide authoring, Nushell tasks are embedded directly in markdown chapters using fenced directive blocks:

```markdown
:::nushell { name: "validate-input", tags: [agent] }
let input = $in.bindings
# ... validation logic ...
{ payload: $input, signals: { validated: true } }
:::
```

### Attributes

| Attribute | Required | Description |
|-----------|----------|-------------|
| `name` | Yes | The task's name. Steps refer to it (`:::step { task: "..." }` or `tasks: [...]`). A block without a name produces no task. |
| `tags` | No | Audience filtering tags (e.g., `[agent]`, `[agent, coder]`) |
| `role` | No | `"directive"` (together with `for`) marks the block as flow logic for a stage or step rather than a task. See [Directives and JSONLogic](./directives.md). |

### How It Works

- Each named block becomes a Task. Ingest is content-addressed: re-ingesting an unchanged script reuses the existing task version, and a changed script creates a new one. There is no version attribute to bump.
- A `:::nushell` block nested directly inside a `:::step` is private to that step, so two steps can each nest a task with the same name without colliding.
- If the guide has a `scripts/<name>.nu` file, its content is used as the script for the block named `<name>` instead of the inline content. This lets you keep longer scripts in ordinary `.nu` files.
- Tags (e.g., `tags: [agent]`) control audience filtering via render profiles. Blocks tagged `[agent]` only appear in agent-facing renders.
- The script must conform to the `{ payload, signals }` return contract.

### Example: Multi-task Step

Tasks in a step run in authored order. Each task's `payload` is merged into `$in` for the next one, so a later task can read an earlier task's fields directly:

```markdown
:::nushell { name: "collect-personal-data" }
let b = $in.bindings
if ($b.name? | is-empty) {
    error make { msg: "Missing required binding: name" }
}
{
    payload: { name: ($b.name | str trim), work_history: ($b.work_history? | default "") }
    signals: { has_history: ($b.work_history? | is-not-empty) }
}
:::

:::nushell { name: "format-resume", tags: [agent] }
# `name` and `work_history` arrive from the previous task's payload.
let markdown = $"# ($in.name)\n\n($in.work_history)"
{ payload: { markdown: $markdown }, signals: { chars: ($markdown | str length) } }
:::
```

---

## Testing a Task Before Ingest

There is no standalone harness that reproduces the engine. Three things do work:

1. **Parse-check the whole guide** with the same parser ingest uses, without a database:

   ```bash
   cargo run -p dapple-prompt-api --bin guide-validate -- path/to/my-guide
   ```

   It exits 0 when ingest would accept the guide. It catches commands the embedded parser rejects, including some that a system `nu` accepts.

2. **Run a task's pure-Nushell logic** in a system `nu`, with a hand-written `$in`. Save the block body as `task.nu` and a fixture such as `{"bindings": {"name": "Ada"}}` as `fixture.json`, then:

   ```nushell
   open fixture.json | do { source task.nu }
   ```

   This only works for scripts that use standard Nushell commands. Dapple's built-ins (`prompt send`, `document render`, `dataset open`, ...) exist only inside the engine.

3. **Run it end to end**: ingest the guide, create a journey, bind the slots, create a dispatch, and read the attempt from `GET /api/dispatches/{id}/task_attempt`. `examples/run-hello-dapple.sh` and `examples/README.md` show the full sequence.

See [Testing & Debugging](./testing-debugging.md) for more.

---

## Notes

- Prefer simple, focused scripts: one clear job per task.
- Document the bindings a task reads in a short header comment.
- **Privacy:** If processing resumes, mask PII in signals and in example data in shared Brief Packs.
