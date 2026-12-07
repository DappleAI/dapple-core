# Prompt Execution and Routing

> **Audience:** :wrench: Prompt Engineers
>
> *Product readers can skip this chapter.*

This chapter explains, at an author-facing level, how the prompt conduit routes your prompts to LLM providers and streams back results.

---

## What the Conduit Does

The conduit is a **provider-agnostic routing layer** that sits between your Playbook tasks and LLM providers. When a task calls `prompt send`, the conduit:

1. **Resolves** the inference profile to determine which model and provider to use
2. **Renders** the prompt template, substituting `$variable` references with the data the task piped in
3. **Routes** the rendered prompt to the appropriate LLM backend
4. **Streams** the response back via Server-Sent Events (SSE)
5. **Stores** all interactions for debugging and replay

---

## Inference Profile Resolution

Model configuration for guide-authored workflows is defined via `:::inference_profile` directives. See [Defining Inference Profiles](./defining-inference-profiles.md) for the authoring side.

At runtime, the conduit resolves inference profiles using the following logic:

1. Look up the profile configs attached to the journey's inference profile
2. Match against the prompt's path object ID
3. Fall back through progressively less specific matches until a compatible backend is found

### Release Chain

Template resolution uses a fallback chain from most specific to least specific:

```
@provider:lineage/tier:release    (most specific)
@provider:lineage/tier
lineage/tier:release
lineage/tier
lineage                           (least specific)
```

---

## LLM Backends

The conduit supports multiple LLM backends, selected based on the `lineage_key` from the resolved inference profile.

| Backend | Lineage Key | Requirements |
|---------|-------------|--------------|
| Anthropic | `claude-3-5`, `claude-4-6` | `ANTHROPIC_API_KEY` environment variable |
| Local (mistral.rs) | `mistral`, `local` | `MISTRALRS_MODEL_ID` set to a GGUF model repo |
| Stub | `stub` | None (always available, echoes input for testing) |

If an inference profile picks a model with no matching backend, the conduit falls back to the stub backend. With no profile and no configured model, the prompt fails unless `LLM_BACKEND=stub` is set.

---

## Prompt Template Rendering

Prompt templates use plain `$variable` substitution: each `$name` is replaced by the value of `name` from the template context. Strings are inserted as-is; numbers and booleans as text; arrays and records as JSON. There are no conditionals or loops; put that logic in the task.

```text
You are a helpful assistant that reviews resumes.

Candidate: $full_name
Resume:
$resume_markdown
```

### Template Context

The context is built from, lowest precedence first:

1. **Attempt context** -- the accumulated data of the current task attempt
2. **Visible slots** -- the value slots visible to the task (`_visible_slots` lists their names)
3. **The piped input** -- the record the task pipes into `prompt send`, which wins on any clash

A `$name` the context doesn't hold is left in the text unchanged, not replaced with an empty string. Keys of the piped record that the template doesn't use are still sent to the model, as a JSON message, so every value reaches it exactly once.

---

## SSE Streaming

The conduit returns responses as Server-Sent Events for real-time streaming.

### Event Types

| Event | Description | Payload |
|-------|-------------|---------|
| `started` | Request started | `{ request_id, engine, prompt_object_id }` |
| `token` | Output token | `{ token }` |
| `done` | Completion | `{ output_tokens, input_tokens, latency_ms, finish_reason }` |
| `error` | Error occurred | `{ code, message, retryable }` |

### Consuming SSE in Nushell

The `prompt send` command handles SSE internally:

```nushell
{ resume_markdown: $in.bindings.resume_markdown } | prompt send "resume-reviewer"
```

---

## Using Prompt Commands in Tasks

The conduit is accessed from tasks via custom Nushell commands. See [Custom Nushell Commands](./custom-nu-commands.md) for full documentation.

| Command | Description |
|---------|-------------|
| `prompt send` | Send a prompt to the conduit and receive a response |
| `prompt retry` | Retry a failed prompt with the same context |
| `prompt reset` | Reset the conversation state |

### Example Task

A task pipes a record into `prompt send`, names the prompt, and gets back a record: `text` (the reply), `input_tokens`, `output_tokens`, `latency_ms`, `model` and `request_id`.

```nushell
let resume = $in.bindings.resume_markdown

let review = ({ resume_markdown: $resume } | prompt send "resume-reviewer")

{
    payload: { review: $review.text }
    signals: {
        input_tokens: $review.input_tokens
        output_tokens: $review.output_tokens
    }
}
```

### What the Task Provides

Only the prompt name and the piped record. The task sets no environment variables and passes no model options: the conduit resolves the model, provider and sampling settings from the journey's inference profiles, and the engine supplies the conduit's address and the current task attempt to `prompt send` itself.

---

## Error Handling

### Error Types

| Code | Description | Retryable |
|------|-------------|-----------|
| `engine_error` | Failed to resolve engine config | No |
| `context_error` | Failed to fetch attempt context | No |
| `template_error` | Failed to render prompt | No |
| `llm_error` | Backend execution failed | Yes |
| `stream_error` | Streaming failed mid-response | Yes |

### Handling Errors in Tasks

If `prompt send` fails, it raises a Nushell error. Left alone, that fails the task attempt: the step stops, nothing is bound, the message lands in the attempt's `error_detail`, and the step can be retried by creating a new dispatch. That is usually what you want.

When a model reply is optional, catch the error and say so in `signals`:

```nushell
let resume = $in.bindings.resume_markdown

let review = try {
    ({ resume_markdown: $resume } | prompt send "resume-reviewer").text
} catch {
    null
}

{
    payload: { review: ($review | default "") }
    signals: { review_skipped: ($review == null) }
}
```

To fail on purpose with your own message, use `error make { msg: "..." }`.

---

## Configuration

### LLM Backend Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `ANTHROPIC_API_KEY` | (none) | Enable Anthropic backend |
| `MISTRALRS_MODEL_ID` | (none) | Enable local inference with mistral.rs: a Hugging Face GGUF repo, such as `bartowski/Mistral-7B-Instruct-v0.3-GGUF` |
| `MISTRALRS_GGUF_FILE` | `Mistral-7B-Instruct-v0.3-Q4_K_M.gguf` | GGUF file in that repo |
| `MISTRALRS_TOK_MODEL_ID` | `mistralai/Mistral-7B-Instruct-v0.3` | Source of the tokenizer and chat template |
| `LLM_BACKEND` | (none) | `stub` answers from the stub model when no real model is configured |
| `HF_TOKEN` | (none) | HuggingFace token for gated models |

### Starting the Conduit

```bash
# With Anthropic
ANTHROPIC_API_KEY=sk-ant-... cargo run -p dapple-prompt-conduit

# With local Mistral
MISTRALRS_MODEL_ID=bartowski/Mistral-7B-Instruct-v0.3-GGUF cargo run -p dapple-prompt-conduit

# Stub only (for testing)
LLM_BACKEND=stub cargo run -p dapple-prompt-conduit
```

---

## Best Practices

### For Prompt Authors

1. **Design prompts to be provider-agnostic** -- The conduit may route to different providers
2. **Use optional template sections** -- Don't require all variables
3. **Include examples in prompts** -- Help the model understand expected format
4. **Keep context focused** -- Don't include unnecessary data
5. **Test with different backends** -- Behavior may vary by provider

### For Production

1. **Monitor latency** -- Track `latency_ms` in `done` events
2. **Check token usage** -- Compare `input_tokens` vs `output_tokens`
3. **Set up fallbacks** -- Configure multiple backends
4. **Review stored responses** -- Use the database for analysis and debugging

---

## Inspecting Prompts

Every `prompt send` is stored with its task attempt. To see the exact messages sent to the model and the replies, call:

```
GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses
```

`GET /api/dispatches/{id}/task_attempt` lists the attempts, with each one's status, payload (`context_data`), signals and `error_detail`.

---

## Notes

- OpenAI backend is planned but not yet implemented.
- Additional LLM backends (Cohere, HuggingFace) are on the roadmap.
