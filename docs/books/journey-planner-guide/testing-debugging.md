# Testing & Debugging Playbooks

> **Audience:** :wrench: Prompt Engineers · :robot: Agents

Author-level testing guidance for Playbooks and Tasks.

---

## Local Testing

There is no local harness that reproduces the engine: tasks receive their input as `$in` and return `{ payload, signals }`, and nothing is read from or written to files or environment variables. Test in three layers, cheapest first.

### 1. Parse-check the guide

`guide-validate` runs the same parse and plan steps as ingest, against a guide directory on disk, with no database:

```bash
cargo run -p dapple-prompt-api --bin guide-validate -- path/to/my-guide
```

It exits 0 when ingest would accept the guide, and prints warnings and errors otherwise. Task scripts are parsed by the embedded Nushell parser, which is stricter than a system `nu` (for example, it rejects `str lowercase`, which is not a real command). Run it in CI before every ingest.

### 2. Run a task's logic with a fixture

For a task that uses only standard Nushell commands, run its body in a system `nu` with a hand-written `$in`. Save the block body as `task.nu` and the input as `fixture.json`:

```json
{ "bindings": { "name": "Test User", "email": "test@example.com" } }
```

```nushell
open fixture.json | do { source task.nu }
# => { payload: { ... }, signals: { ... } }
```

Check that the result is a record with a `payload` and a record of `signals`, and that a missing required binding raises an error.

To simulate a later task in the same step, merge the earlier task's payload into the fixture the way the engine does (payload keys at the top level of `$in`, next to `bindings`):

```nushell
let first = (open fixture.json | do { source collect-personal-data.nu })
open fixture.json | merge $first.payload | do { source format-resume.nu }
```

This does not work for tasks that call Dapple's built-in commands (`prompt send`, `document render`, `dataset open`, `binding open`, ...): those exist only inside the engine. Test those end to end.

### 3. Run it end to end

Ingest the guide, create a journey, bind the operator slots, create a dispatch, and read the result. `examples/run-hello-dapple.sh` does the whole sequence; `examples/README.md` walks through it one call at a time. Use a small, representative set of answers and keep them with the guide so the run is repeatable.

---

## Debugging Tips

### Read the task attempts

Every run of a task is recorded as a task attempt. Start here (`$API` and `$AUTH` are set up as in `examples/README.md`):

```bash
curl -s -H "$AUTH" "$API/api/dispatches/$DISPATCH_ID/task_attempt" | jq
```

Each attempt carries:

- `status` — `queued`, `running`, `ok`, `failed`, `canceled` or `unsafe`.
- `context_data` — the task's `payload`.
- `context_metadata` — includes `signals` (what the task returned) and, for failures, `error_class` (`deterministic` or `transient`).
- `error_detail` — the error message when the attempt failed.

For one attempt, `GET /api/dispatches/{id}/task_attempt/{attempt_id}`; for its full history, `.../{attempt_id}/events`. `GET /api/dispatches/{id}` gives the dispatch's own status, and `GET /api/journeys/{id}/steps` shows which slots are bound and which steps are done.

### Use signals for diagnostics

A task has no log file. Return what you want to see in `signals`: counts, sizes, which branch ran. They are stored on the attempt whether or not the step succeeds.

```nushell
let items = ($in.bindings.items? | default [])
let kept = ($items | where {|i| $i.score > 0.5 })
{
    payload: { kept: $kept }
    signals: { received: ($items | length), kept: ($kept | length), threshold: 0.5 }
}
```

### Fail with a clear message

When an input is wrong, stop with `error make` and say which task and which binding. The message lands in the attempt's `error_detail`:

```nushell
if ($in.bindings.email? | is-empty) {
    error make { msg: "collect-personal-data: missing required binding 'email'" }
}
```

### Debug LLM prompts

Every `prompt send` is recorded with the full rendered messages (including the guide frame, dispatch context and retrieved excerpts) and the model's response:

```bash
curl -s -H "$AUTH" \
  "$API/api/dispatches/$DISPATCH_ID/task_attempt/$ATTEMPT_ID/prompt_responses" | jq
```

Read this before changing a prompt: it shows exactly what the model saw.

### Check what the task received

With `RUST_LOG=debug`, the flow runner logs the keys of each task's `$in` before it runs (`execute_dispatch: task $in keys before execution`). If an expected binding is missing, check `GET /api/journeys/{id}/steps` to see whether the slot is bound at all.

---

## Pre-Release Checklist

Before publishing a Playbook or BriefPack:

- [ ] **`guide-validate` passes** — The guide parses with the same parser ingest uses
- [ ] **Sample answers included** — A fixture of bindings for each Task, or a set of answers for an end-to-end run
- [ ] **Privacy/PII review completed** — Mask sensitive data in examples and in `signals`
- [ ] **Return contract checked** — Every Task returns `{ payload, signals }`, and each computed output's `source_path` matches a key in the payload
- [ ] **Error paths tested** — Missing or bad bindings fail with a clear `error make` message
- [ ] **Idempotency verified** — Tasks can be safely re-run
- [ ] **End-to-end run passes** — Ingest, journey, bindings and dispatch work with sample answers

---

## Common Issues

| Symptom | Likely Cause | Fix |
|---------|--------------|-----|
| Ingest rejects a task script | A command the embedded parser doesn't know, an external command (`^...`), or `$env` mutation | Run `guide-validate` locally; use Nushell built-ins and Dapple commands only |
| Attempt `failed` with "Contract violation" | Script returned something other than `{ payload, signals }` | Make the last expression a record with `payload` (and a record of `signals`) |
| Attempt `failed` reading a binding | The slot isn't bound yet, or its name differs from the value-slot name | Check `GET /api/journeys/{id}/steps`; read optional slots with `$in.bindings.slot?` |
| Step failed and is not re-run automatically | A `deterministic` error (script bug) | Fix the script, re-ingest, and create a new dispatch |
| Task succeeds but the finished artifact never shows in the Debrief | Assembly step has no computed `:::brief-output` to bind the payload into a value slot | Add `:::brief-output { source: "computed" }` exposed on the producing step — see [A task succeeds but its result never appears](#a-task-succeeds-but-its-result-never-appears) |
| Step stops partway; later tasks in the step never run; the step won't retry | A task set `signals.unsafe = true` (a deliberate veto) | The step ends in the terminal `unsafe` phase (non-retryable, unlike an ordinary failure which retries). Check the vetoing attempt's `signals.reason` for why — see [A task vetoes the step](#a-task-vetoes-the-step-signalsunsafe--true) |

---

## A task vetoes the step (`signals.unsafe = true`)

A task can **veto** its step by returning `signals.unsafe = true` (optionally with a `signals.reason`). This is different from an ordinary failure:

- The step ends in the **terminal `unsafe` phase** and **does not retry** — re-dispatching will not re-run it. (An ordinary task failure, by contrast, retries via re-dispatch.)
- Because a step is an **ordered, fail-together** unit, any **later tasks in the same step do not run**.
- A computed `:::brief-output` in that step **never publishes** — computed outputs publish only when the whole step completes successfully. This is why a safety/validation task belongs **in the same step, after the producer**: a veto there keeps the unsafe value from ever going live.

To diagnose: `GET /api/dispatches/{id}/task_attempt` → find the attempt with status `unsafe` and read `context_metadata.signals.reason`. If the veto is unexpected, fix the condition in the task script that sets `signals.unsafe`.

---

## A task succeeds but its result never appears

**Symptom.** The journey runs all the way through. The final "assembly" step — the
one that stitches the operator's picks into the finished artifact — *succeeds*.
Yet the operator's Debrief sits in a working/waiting state and the finished
artifact never shows. It reads as "stuck" or "taking forever" even though nothing
is actually running.

**This is almost never an LLM hang.** Rule that out first:

- `GET /api/dispatches/{id}/task_attempt` → the assembly task's `status` is `ok`
  (not `running` / `failed`). If it is `ok`, the model finished and the problem is
  *downstream of execution*.
- Ignore any `running` you see on a task-attempt **row** in the database. That
  `status` column is an insert-time placeholder the runtime never overwrites; the
  **effective** phase is the latest attempt event, which the task-attempts
  endpoint already resolves for you. Diagnose from the endpoint's phase, never
  from the raw row.

**Root cause: a task payload is not a journey value.** A task returning
`{ payload, signals }` does **not** put that payload into the journey. A value
becomes part of the journey state — and therefore visible to the operator and to
`GET /api/journeys/{id}/steps` — only when it is **bound to a value slot**. There
are exactly two ways a slot gets bound:

| Binding | Authored by | Binds when |
|---|---|---|
| Operator pick | `:::brief-input` (`producer: "operator"`) | the operator submits the control |
| Computed output | `:::brief-output { source: "computed" }` (`producer: "computed"`) | once the producing step coheres (all its tasks succeed, no `unsafe` veto) — the runtime extracts `source_path` from the step payload |

If your assembly step has **no computed `:::brief-output`**, the assembled payload
lands only in the dispatch task-attempt event log. The journey never sees it and
the UI has no deliverable to render. The task did the work — *the guide never
asked for the result.*

There are two shapes of this bug, told apart by what
`GET /api/journeys/{id}/steps` reports for the assembly step:

- **No computed slot listed at all.** You never declared an output. By the binding
  rules the stage may even report `done: true` — its only exposed slots are the
  operator picks, and those *are* bound — but nothing captured or rendered the
  result, so the chapter still looks unfinished. *This is the common one for
  "assembly" stages.*
- **A computed slot listed with `bound: false`.** You declared the output, but the
  runtime couldn't produce it, so the stage is genuinely stuck at `done: false`
  (the done-rollup counts computed outputs — see the
  [start-vs-done asymmetry](./value-slot-overlays.md#computed-outputs-are-produced-by-a-step-not-bound-by-an-operator)).
  Read `context_metadata.computed_outputs[].outcome` on the step's last `ok`
  task attempt for the reason (the external API exposes it as `computed_outputs`):
  `source_path_missing` (your `source_path` matches no key in the payload) or
  `type_mismatch` (the extracted value's shape ≠ the slot's `kind`).

**The fix.** Declare a value slot for the deliverable and produce it with a
computed output that is **named**, **listed in its brief's `units`**, and whose
slot is **exposed on the producing step** (all three required):

```
# the assembly task returns { payload: { title, closer, body_sections, ... }, signals: {} }

:::value_slot { name: "assembled_story", kind: "json" }
:::

:::brief-output { name: "assembled-story-output", source: "computed",
                  slot: "assembled_story", source_path: "." }
:::

:::brief { name: "assemble-brief", units: ["assembled-story-output"] }
:::

:::step { name: "Assemble the story", task: "assemble", expose: ["assembled_story"] }
:::
```

- **Name the output and list that name in its `:::brief`'s `units`** — the
  brief→output association is by name (exactly like inputs). An unnamed output is
  dropped at parse; one absent from every `units` never materializes.
- **Expose the output's slot on its producing step** — the runtime only binds a
  computed output on a step that exposes its slot (see
  [Computed outputs are produced by a step](./value-slot-overlays.md#computed-outputs-are-produced-by-a-step-not-bound-by-an-operator)).
- `source_path: "."` captures the **whole** payload — use it when the step produces
  a *single* computed output. To surface individual fields instead, declare a slot
  per field and point each output at a JSON pointer: `source_path: "/title"`,
  `source_path: "/closer"`, `source_path: "/body_sections"`.
- Match `kind` to the value: a structured object is `kind: "json"`; a single
  string field is `kind: "text"`.
- Re-ingest after editing. Adding an output forks a new guide version, so
  **in-flight journeys keep their old shape** — start a fresh journey to see the
  change.

**Binding is not display.** A computed `:::brief-output` *binds* the value and
*gates* the stage's `done` rollup — it does **not** render anything on its own. If
you bind the whole structured payload (`source_path: "."`) the only thing that can
show it is the runtime's raw task-payload fallback, which dumps a `json` object
field-by-field (the "I get an outline, not a story" symptom). To present a clean
deliverable: lift the prose field into the slot (have the task return
`{ "story": "…" }`, bind with `source_path: "/story"`) **and** add a deliverable
`:::brief-markdown` unit that interpolates the slot:

```markdown
:::brief-markdown { name: "assemble-deliverable", interpolates: ["assembled_story"] }
## Your finished story

$assembled_story
:::
# …then list "assemble-deliverable" in the brief's units alongside the output.
```

The `$slot` is substituted server-side with the journey's bound value when the
brief-form is served, and the unit renders in the post-completion result view.

**Rule of thumb.** Every task whose output the operator is meant to *see* must end
at a computed `:::brief-output` exposed on the step that produces it (to bind it and
reach `done`), **plus** a deliverable `:::brief-markdown` to render it. If the result
has no slot to land in, it does not exist as far as the journey is concerned.

---

## Validate Before Ingest

Before running a full ingest, use dry-run mode to validate your guide without writing to the database.

### SDK Dry Run

```rust
use dapple_sdk::{DappleClient, types::IngestParams};

let client = DappleClient::with_api_token("https://api.example.com", "dpl_token");
let response = client.guides().ingest_from_dir(
    &std::path::Path::new("./my-guide"),
    IngestParams { dry_run: true, source_path: None },
).await?;
```

### curl Dry Run

```bash
tar czh -f my-guide.tar.gz -C my-guide/ .
curl -X POST "https://api.example.com/api/guides/ingest?dry_run=true" \
  -H "Authorization: Bearer dpl_token" \
  -F "file=@my-guide.tar.gz"
```

### What to Check

The dry-run response includes:
- `valid` -- Whether the guide parsed without errors
- `errors` -- Fatal issues that would prevent ingest
- `warnings` -- Non-fatal issues (unnamed blocks, missing Fluent keys)
- `summary` -- Entity counts (chapters, blocks, assets, derived objects)

Run dry-run validation in your CI pipeline to catch issues before deployment.

---

## Verify Derived Objects

After a successful ingest, confirm that derived entities were created correctly:

```rust
// Verify guide exists
let guide = client.guides().get_by_slug("my-guide").await?;

// Verify tasks
let tasks = client.tasks().list_by_slugs(
    vec!["task-name".into()],
    None,
).await?;

// Verify playbook
let playbooks = client.playbooks().list_by_slugs(
    vec!["my-guide".into()],
    None,
).await?;
```

---

## Common Ingest Errors

| Error | Cause | Fix |
|-------|-------|-----|
| "No 'file' field found in multipart request" | Wrong multipart field name | Use `file` as the field name |
| "Tarball exceeds maximum size" | Over 50 MB | Remove unnecessary assets or split guides |
| "Tarball contains symlinks" | Symlinks in archive | Use `tar czh` (dereference) when creating |
| "No guide.toml found" | Missing or misplaced guide.toml | Ensure guide.toml is at the tarball root or in a single top-level directory |
| "Failed to parse guide" | Syntax error in guide.toml, SUMMARY.md, or chapter | Check the error message for file and line |
| "invalid semver version" | Bad version in guide.toml | Use valid semver: "1.0.0", "0.1.0-dev" |
| "unknown deprecation level" | Invalid deprecation level | Use: deprecated, retired, or quarantined |
| "Guide patch failed" | Wrong path_object_id in PATCH URL | Verify the UUID matches an existing guide path |
