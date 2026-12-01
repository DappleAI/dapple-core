# Artifacts & Files

> **Audience:** Prompt Engineers · Developers · Agents

This document describes what a Task produces and where it ends up. There is no output directory and no file a task is expected to write. A task's results are data in the record it returns, value-slot bindings made from that data, and assets created by Dapple's built-in commands.

---

<!-- ANCHOR: artifacts -->
## What a Task Produces

"Artifact" is an informal word in these books for anything a task produces. In Dapple Core it is always one of four things:

| Output | What it is | Where it is stored |
|--------|------------|--------------------|
| **Payload** | The `payload` field of the record the task returns | The task attempt's `context_data` |
| **Signals** | The `signals` field of the same record | The task attempt's `context_metadata.signals` |
| **Binding** | A value-slot value taken from the step's payload by a computed `:::brief-output` | The journey's bindings, read by later tasks as `$in.bindings.<slot>` |
| **Asset** | A file (PDF, HTML page, image, audio) created by a built-in command such as `document render` | The database, in chunks, referenced by asset UUID |

**Key principle:** a task reads its inputs from `$in.bindings` and returns everything downstream needs in `payload`. It never writes to the filesystem to hand data on.
<!-- ANCHOR_END: artifacts -->

---

<!-- ANCHOR: artifact-json -->
## The Payload

The payload is a task's primary output. Give it named fields, so later tasks and computed outputs can pick out what they need:

```nushell
let data = $in.bindings
{
    payload: {
        resume_markdown: $"# ($data.full_name)\n\n($data.email)"
        section_count: 1
    }
    signals: {}
}
```

What happens to it:

- It is stored as the task attempt's `context_data`, so you can always inspect it later.
- Its top-level keys are merged into `$in` for the next task in the step (`$in.resume_markdown` above).
- When every task in the step has succeeded, each computed `:::brief-output` the step exposes is bound from the step's payload by its `source_path`: `.` (or empty) takes the whole payload, and an RFC 6901 JSON pointer such as `/resume_markdown` takes one field. A failed or vetoed step binds nothing.

```markdown
:::brief-output { name: "resume-preview", slot: "resume_markdown", source: "computed", source_path: "/resume_markdown", display: "markdown" }
:::
```

Once bound, the value is available to every later task in the journey as `$in.bindings.resume_markdown`, in this stage or any other.
<!-- ANCHOR_END: artifact-json -->

---

<!-- ANCHOR: assets -->
## Assets

Files are assets. A task does not create them by writing to disk (it can't: tasks run in a sandbox). It calls a built-in command that produces the file, stores it in the database, and returns its asset UUID:

```nushell
let doc = ($in.bindings.resume_markdown | document render "Resume")
{
    payload: {
        resume_pdf: $doc.asset_id         # the PDF
        resume_html: $doc.html_asset_id   # the same document as a self-contained HTML page
    }
    signals: {}
}
```

Put the UUID in the payload and bind it to an `asset` value slot with a computed `:::brief-output` (for example `display: "file"` for a download card). Other commands that produce assets include `imagine` and `synth`.

Assets that arrive as bindings are UUIDs too. A `dataset` slot is the exception in shape: `$in.bindings.<slot>` is an envelope `{ asset_id, tables, sample? }`, and the rows are read with `dataset open $asset_id --wait`.

Clients download an asset's bytes with `GET /api/assets/{id}/content`.
<!-- ANCHOR_END: assets -->

---

<!-- ANCHOR: checkpoint -->
## Human Review

There is no checkpoint file. Human review is an ordinary step that **exposes an operator input**: the step can't be dispatched until the user has answered, and the answer becomes a binding like any other.

```markdown
:::value-slot { name: "review_notes", kind: "text" }
:::

:::brief-input { name: "review-notes-input", control: "textarea", slot: "review_notes" }
:::

:::step { name: "review-step", expose: ["review_notes"] }

:::nushell { name: "record-review" }
let notes = ($in.bindings.review_notes? | default "" | str trim)
{ payload: { review_notes: $notes }, signals: { has_notes: ($notes | is-not-empty) } }
:::

:::
```

Every step needs at least one task, so even a review step has one; here it just returns the reviewer's notes. `GET /api/journeys/{id}/steps` shows which slots each step is still waiting for. Later tasks read the notes from `$in.bindings.review_notes`.
<!-- ANCHOR_END: checkpoint -->

---

<!-- ANCHOR: logs -->
## Logging & Traces

Tasks don't write log files. What they report goes in `signals`, and the platform records the rest:

| What you want to see | Where to find it |
|----------------------|------------------|
| A task's status and output | `GET /api/dispatches/{id}/task_attempt`: each attempt's `status`, `context_data` (the payload), `context_metadata` (including `signals`) and `error_detail` |
| One attempt's history | `GET /api/dispatches/{id}/task_attempt/{attempt_id}/events` |
| The exact messages sent to a model, and its replies | `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses`, one entry per `prompt send` |
| Which keys a task received in `$in` | The flow runner's log at `RUST_LOG=debug` ("execute_dispatch: task $in keys before execution") |

Use `signals` for counts and flags that help you understand a run:

```nushell
let items = ($in.bindings.items? | default [] | uniq)
{
    payload: { items: $items }
    signals: { items_found: ($items | length), deduped: true }
}
```

The external API returns `signals` (and the outcome of each computed output) on `GET /api/dispatches/{id}/task_attempts`, so keep internal details out of them.
<!-- ANCHOR_END: logs -->

---

<!-- ANCHOR: async -->
## Long-Running Work

There is no pending file and no separate worker to resume a task. A task simply runs until it returns: `prompt send` waits for the model's reply, and `dataset open --wait` waits for extraction. While it runs, the task attempt's status is `running`.

Clients follow progress by polling `GET /api/dispatches/{id}` and the task attempts, or `GET /api/journeys/{id}/steps` to see when a step's outputs are bound.
<!-- ANCHOR_END: async -->

---

<!-- ANCHOR: errors -->
## Errors

A task fails when its script raises an error: any Nushell error, including a built-in command that fails. To fail on purpose, use `error make`:

```nushell
let email = ($in.bindings.email? | default "" | str trim)
if ($email | is-empty) {
    error make { msg: "email is required" }
}
```

The attempt ends in the `failed` phase, the step stops, and the error message is stored in the attempt's `error_detail`. Nothing is bound. To retry, create a new dispatch for the step.

Failures are classified. A script error (a language or shape error) is `deterministic`: running it again would fail the same way, so the runtime won't re-dispatch it automatically; fix the guide, re-ingest, and create a new dispatch. A failing command or network call is `transient` and may be retried.

If the task ran but its result must not be used, return `signals.unsafe = true` (optionally with a `reason`) instead of raising an error. The attempt ends in the terminal `unsafe` phase, the step stops, and it must not be re-dispatched.
<!-- ANCHOR_END: errors -->

---

## Summary

| Output | Produced by | Read by |
|--------|-------------|---------|
| Payload | The task's return value | The next task in the step (`$in`), computed outputs, the API (`context_data`) |
| Signals | The task's return value | The API (`context_metadata.signals`); `unsafe` stops the step |
| Binding | A computed `:::brief-output`, when the step succeeds | Every later task (`$in.bindings`), clients (`/steps`, `/stages`) |
| Asset | Built-in commands such as `document render` | Payloads and bindings by UUID; clients via `/api/assets/{id}/content` |
| Error | A script error or `error make` | The API (`error_detail`) |
