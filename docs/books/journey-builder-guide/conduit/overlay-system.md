# Overlay System

> **Audience:** Backend Developers · Platform Engineers

Overlays decide which value slots a node of the playbook shows. An overlay is an `expose` or `mask` entry for one value slot, authored on a stage, a step or a task (`rev.playbook_stage_overlays`, `rev.playbook_step_overlays`, `rev.playbook_task_overlays`). The conduit uses them for two things: the visible-slot list in the template context, and the binding blinders described below.

## Cascade

A task's overlays are resolved along its stage → step → task cascade; the narrowest node that mentions a slot wins. The same cascade drives the per-step and per-stage DONE rollups and the dispatch-ready gate. See `docs/books/journey-planner-guide/value-slot-overlays.md` for how authors write them.

## Visible Slots

The `OverlayService` resolves which value slots are visible to a prompt:

```rust
let visible_slots = overlay_service
    .resolve_visible_slots(playbook_task_id)
    .await?;
```

Visible slots are injected into the template context as `_visible_slots`:

```text
Available slots: $_visible_slots
```

This renders as a JSON array of slot names.

## Binding Blinders (task-context filter)

The overlay cascade also filters the **conduit-facing binding context** — the
`## Bindings` section (and derived asset list + brief values) of the
`# Dispatch Context` system message. The filter runs **server-side in
dapple-prompt-api's `resolve_task_context`**, so the payload the conduit
fetches is already blinded; the conduit itself needs no overlay knowledge for
this path.

The presence rule (via `select_overlay_cascade_for_task`, which keeps masked
rows so the two cases are distinguishable):

- **Zero overlays anywhere on the task's stage→step→task cascade** → the full
  journey binding pool stays visible. Blinders are opt-in per node; guides
  without overlays behave exactly as before.
- **Any overlays on the cascade** → only the overlay-exposed slots survive
  into the conduit's view (narrowest-wins resolution, same cascade as gating).

Two deliberate boundaries:

- **The engine is never blinded.** `$in.bindings.*` seeding in the dispatch
  runner stays journey-chain-wide and order-independent (the flow crate's
  "Binding read availability" invariant). Blinders act only at the LLM-facing
  render boundary.
- **The task script's own `prompt send` pipeline is not covered.** Whatever a
  script pipes in arrives as `context_data`; that channel is author-owned.
  `## Prior Task Outcomes` summaries are also unfiltered in V1.

The `_visible_slots` template stub channel above is additive metadata (names
and kinds, never values) and treats "no overlays" as an empty list — that
asymmetry is intentional; the stub is not a withholding mechanism.

## Use Cases

- Show a step's pane only the slots that step needs or produces
- Keep distractor bindings out of a prompt's view (blinders — see above)

Overlays do not choose the model or provider; that comes from the task's inference profile.

## Tracing & Storage

### Prompt Response Storage

Each prompt execution is stored in the database:

| Field | Description |
|-------|-------------|
| `attempt_id` | The task attempt that called `prompt send` |
| `prompt_id` | Which prompt was executed |
| `step_task_id` | Task context |
| `maker_key`, `engine_key`, `engine_version` | Backend used |
| `request_messages` | Rendered prompt messages (JSON) |
| `response_content` | Complete response text |
| `input_tokens`, `output_tokens` | Token counts |
| `latency_ms` | Execution time |
| `finish_reason` | Why generation stopped |
| `started_at`, `completed_at` | Timestamps |

### Reading Stored Responses

Tasks do not need to save prompts or responses themselves. Read them through the API:

- `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses` — every prompt the attempt sent, with the full rendered `request_messages` (platform frame, guide frame, dispatch context, reference context, template messages, user message) and the response.
- `GET /api/dispatches/{id}/prompt_responses` — the same for a whole dispatch.

## Error Handling

### Error Types

| Code | Description | Retryable |
|------|-------------|-----------|
| `model_error` | Failed to resolve model config | No |
| `context_error` | Failed to fetch attempt context | No |
| `overlay_error` | Failed to resolve overlays | No |
| `template_error` | Failed to render prompt | No |
| `llm_error` | Backend execution failed | Yes |
| `stream_error` | Streaming failed mid-response | Yes |

### Handling Errors in Tasks

When the conduit reports an error, `prompt send` raises a Nushell error. If the script does not catch it, the task fails: the message is stored as the attempt's `error_detail`, and the failure is classified `transient`, so a pure-compute step can be re-dispatched automatically within its retry cap. Usually that is what you want:

```nushell
let notes = $in.bindings.notes
let summary = ($notes | prompt send "summarize-notes")
{ payload: { summary: $summary } }
```

Do not catch the error and return a placeholder payload: the attempt would be recorded as `ok` and the step's computed outputs extracted from the placeholder. `prompt retry` is not implemented (it always raises an error); to try again, call `prompt send` again.

## Best Practices for Production

1. **Monitor latency** — Track `latency_ms` in stored responses
2. **Check token usage** — Compare `input_tokens` vs `output_tokens`
3. **Review stored responses** — Use database for analysis
