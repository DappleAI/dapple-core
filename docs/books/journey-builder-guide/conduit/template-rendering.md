# Template Rendering

> **Audience:** Backend Developers · Prompt Engineers

The `TemplateService` renders a prompt in two steps: it picks the prompt body that best fits the resolved model, then fills in `$variable` placeholders from the context data.

## Template Syntax

A prompt body is plain text with `$variable` placeholders. Guides keep them in `prompts/<prompt-name>/<locale>[.<lineage>[.<tier>]].md`:

```text
Write four tagline options for this product.

Product: $product
Audience: $audience
```

- A variable name starts with a letter or `_`, followed by letters, digits or `_`. `$1.2 million` is left alone.
- Strings, numbers and booleans are inserted as text, `null` as an empty string, and arrays and objects as JSON.
- Inserted values are not scanned again, so a value that contains `$name` stays as it is.
- There are no conditionals, loops or nested paths such as `$user.name`. Prepare the values in the task script instead.

## Template Context

Variables are looked up in this order; the first match wins:

1. **Request context** — The record the task pipes into `prompt send`
2. **Visible slots** — The name, kind and id (not the value) of each value slot visible to the task, plus `_visible_slots`, the list of their names
3. **Attempt context** — Data already recorded on the task attempt

For `{ product: "Trail mug", audience: "hikers" } | prompt send "tagline-options"`, `$product` becomes `Trail mug`.

Any part of the request context that the template doesn't use is added after the rendered messages as a JSON user message. Each key therefore reaches the model once, and a template with no placeholders still gets all of its input.

## Missing Variables

A placeholder with no matching key stays in the prompt as written:

```text
Hello, $name!     → "Hello, $name!" when there is no `name`
```

Nothing raises an error, so check the rendered prompt if a placeholder might be misspelled. The messages sent to the model are stored in `rev.prompt_responses.request_messages`.

## SSE Streaming

The conduit returns responses as Server-Sent Events (SSE) for real-time streaming.

### Event Types

| `type` | Description | Other fields |
|-------|-------------|---------|
| `started` | Request started | `request_id`, `model`, `prompt_id` |
| `token` | Output token | `content` |
| `done` | Completion | `output_tokens`, `input_tokens`, `latency_ms`, `finish_reason` |
| `asset` | An asset was created, for example by text-to-speech | `asset_id`, `asset_kind`, `mime_type`, `content_length`, `duration_seconds`, `sample_rate`, `text` |
| `error` | Error occurred | `code`, `message`, `retryable` |

### Example SSE Stream

```
data: {"type":"started","request_id":"…","model":"…","prompt_id":"…"}

data: {"type":"token","content":"Hello"}

data: {"type":"token","content":" world"}

data: {"type":"done","output_tokens":2,"input_tokens":150,"latency_ms":1523,"finish_reason":"stop"}
```

### Consuming SSE in Nushell

```nushell
# The prompt command handles SSE internally
{ input: $data } | prompt send "my-prompt"
```

## Using Prompts in Tasks

### What the Task Provides

A task sets no environment variables and passes no model settings. It names the prompt in `prompt send`; the conduit resolves the model and sampling settings from the journey's inference profile, and finds the template from the prompt name.

### Example Task

```nushell
# Send the resume text to the conduit under the named prompt.
let response = ($in.bindings.resume_text | prompt send "resume-data-extractor")

{
    payload: { extracted: $response.text }
    signals: {}
}
```

## Best Practices

### For Template Design

1. **Supply every variable** — A missing one is left in the prompt as `$name`
2. **Include examples** — Help the model understand expected format
3. **Keep context focused** — Don't include unnecessary data
4. **Test with different engines** — Behavior may vary by provider

### For Prompt Authors

1. **Design prompts to be provider-agnostic** — The conduit may route to different providers
2. **Check response format** — Providers may return differently formatted errors
