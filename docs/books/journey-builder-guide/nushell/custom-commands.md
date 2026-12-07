# Custom Commands Reference

> **Audience:** Backend Developers · Prompt Engineers

The dapple-prompt-flow runtime registers custom Nushell commands that tasks can call. They are defined in `crates/dapple-prompt-flow/src/commands/` and registered by `register_dapple_commands` in `commands/mod.rs`. They exist only inside the engine: a system `nu` does not have them.

## Available Commands

This chapter documents a few commands in detail:

| Command | Purpose | Backend |
|---------|---------|---------|
| `prompt send` | Run a prompt bound to the task and return the response | Conduit `/prompt` |
| `madlib` | Fill `[MASK]` tokens with a masked language model | Conduit `/madlib` (ModernBERT MLM) |
| `summarize` | Compress text into a short summary | Conduit `/summarize` (T5) |
| `json-schema` | Infer a JSON Schema from a value | Local (no backend) |

Other commonly used commands include `document render` (Markdown to PDF and HTML assets), `dataset open` and `dataset schema` (read a `dataset` binding), `binding open` (resolve an envelope-delivered binding), `asset ...`, `guide search`, `imagine`, `synth`, and the `fmt ...`, `md ...`, `text ...` and `fluent ...` helpers. Before documenting or relying on a command's flags, check its `signature()` in `commands/<command>.rs`.

## How Commands Find the Conduit

Conduit-backed commands read the `DAPPLE_METADATA` record that the engine puts in each task's environment (see [Nushell Execution Model](../flow/nushell-execution.md#engine-environment)). From it they take:

| Field | Use |
|-------|-----|
| `conduit_url` | Conduit base URL. The flow service fills it from its own `DAPPLE_PROMPT_CONDUIT_URL`; if the field is missing, the command falls back to that environment variable of the flow process |
| `prompt_data` | The prompts bound to the current task, looked up by name |
| `attempt_id`, `playbook_task_id` | Link prompt responses to the attempt |
| `dispatch_id`, `task_id` | Let the conduit fetch the task context (`/api/dispatches/{id}/task_context/{task_id}`) |

Task scripts do not set any of this; the runtime does.

## prompt send - Run a Prompt

```nushell
<input> | prompt send <name>
```

| Argument | Description |
|----------|-------------|
| `name` | Local name of a prompt bound to the current task |

Sends the pipeline input to the conduit, which resolves the model, renders the prompt and its context frames, and calls the backend. Returns a record. For LLM prompts it holds `text` (the reply), `input_tokens`, `output_tokens`, `latency_ms`, `model` and `request_id`; for TTS prompts, the stored audio asset (`asset_id`, `asset_kind`, `mime_type`, `content_length`, `duration_seconds`, `sample_rate`, `text`). Every call is stored as a prompt response linked to the attempt.

```nushell
let input = $in
let notes = $input.bindings.notes
let reply = ($notes | prompt send "summarize-notes")
{ payload: { summary: $reply.text }, signals: {} }
```

Each `prompt send` is independent: there is no conversation state to reset. To try again, call `prompt send` again.

## madlib - Masked Language Model Fill

```nushell
"text with [MASK] tokens" | madlib <prompt> [--top-k <int>] [--verbose]
```

| Argument / Flag | Short | Description |
|-----------------|-------|-------------|
| `prompt` | | Name of an MLM prompt bound to the task (`maker_key = 'mlm'`) — required |
| `--top-k` | `-k` | Number of predictions per mask (default: 1) |
| `--verbose` | `-v` | Return the full predictions record instead of the filled text |

```nushell
"The capital of France is [MASK]." | madlib "fill-blanks"
# "The capital of France is Paris."

"The [MASK] is very [MASK]" | madlib "fill-blanks" --top-k 3 --verbose
# { filled_text: "...", predictions: [...] }
```

The conduit must run with `MLM_ENABLED=true`.

## summarize - Text Summarization

```nushell
<input> | summarize <prompt> [--max-length <int>] [--min-length <int>]
```

| Argument / Flag | Short | Default | Description |
|-----------------|-------|---------|-------------|
| `prompt` | | | Name of a summarization prompt bound to the task (`maker_key = 'summarization'`) — required |
| `--max-length` | `-m` | 150 | Maximum summary length in tokens |
| `--min-length` | `-n` | 20 | Minimum summary length in tokens |

| Input Type | Behavior |
|------------|----------|
| String | Used directly |
| List | Elements joined with newlines |
| Record | Fields formatted as `key: value` lines |

```nushell
"Alice: Hi! How are you?\nBob: Great!\nAlice: Want to grab lunch?" | summarize "dialogue-summarizer"

$in.bindings.transcript | summarize "document-summarizer" --max-length 50
```

The conduit must run with `SUMMARIZATION_ENABLED=true`.

## json-schema - Schema Inference

Infer a JSON Schema (draft-07) from any Nushell value. Runs locally without the conduit.

```nushell
$data | json-schema [--title <string>] [--required-all]
```

| Flag | Short | Description |
|------|-------|-------------|
| `--title` | `-t` | Add a title field to the root schema |
| `--required-all` | `-r` | Mark all object properties as required |

| Nushell Type | JSON Schema Type |
|--------------|------------------|
| `nothing` | `null` |
| `bool` | `boolean` |
| `int` | `integer` |
| `float` | `number` |
| `string` | `string` |
| `list` | `array` |
| `record` | `object` |

```nushell
{ name: "test", age: 30 } | json-schema --title "User" --required-all
# {
#   title: "User",
#   type: "object",
#   properties: {
#     name: { type: "string" },
#     age: { type: "integer" }
#   },
#   required: ["age", "name"]
# }
```

## Error Handling

A conduit-backed command that fails (conduit unreachable, service disabled, unknown prompt name) raises a Nushell error. Unless the script catches it, the task fails: the message becomes the attempt's `error_detail`, and the failure is classified `transient`, so a pure-compute step can be re-dispatched automatically within its retry cap.

Let these errors propagate. Catching one and returning a placeholder payload makes the attempt `ok`, and the step's computed outputs are extracted from the placeholder. If a fallback is genuinely acceptable, record that it was used:

```nushell
let notes = $in.bindings.notes
let summary = try {
    $notes | summarize "dialogue-summarizer" --max-length 60
} catch {
    null
}
if $summary == null {
    { payload: { summary: ($notes | str substring 0..200) }, signals: { summary_fallback: true } }
} else {
    { payload: { summary: $summary }, signals: { summary_fallback: false } }
}
```

## Command Reference Table

| Command | Input | Output | Conduit Required |
|---------|-------|--------|------------------|
| `prompt send <name>` | Any | String (LLM) or record (TTS) | Yes |
| `madlib <prompt>` | String with `[MASK]` | String or record | Yes (MLM) |
| `summarize <prompt>` | String, list, record | String | Yes (summarization) |
| `json-schema` | Any | Record (schema) | No |
