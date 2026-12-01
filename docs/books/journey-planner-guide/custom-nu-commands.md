# Custom Nushell Commands

> **Audience:** :wrench: Prompt Engineers · :robot: Agents
>
> *Product readers can skip this chapter.*

The dapple-prompt-flow runtime provides custom Nushell commands that extend the standard library. This chapter documents three of them: two that call the conduit service to run a small model, and one that runs locally. For the full list of Dapple commands available to a task (`prompt send`, `document render`, `dataset open`, ...), see [Task Execution Runtime → Custom Commands](./dapple-prompt-flow.md#custom-commands).

---

## Available Commands

| Command | Purpose | Backend |
|---------|---------|---------|
| `madlib` | Fill `[MASK]` tokens with contextual predictions | ModernBERT MLM |
| `summarize` | Compress text into concise summaries | T5 (SAMSum) |
| `json-schema` | Infer JSON Schema from data | Local (no backend) |

---

## How Conduit-backed Commands Run

`madlib` and `summarize` work like `prompt send`: the first argument is the name of a prompt available to the task, defined in the guide as an `:::inference_profile` (see [Defining Inference Profiles](./defining-inference-profiles.md)). The runtime knows which conduit to call and which task attempt is running; a script has nothing to configure and reads no environment variables. Each command checks that the named prompt is configured for the right kind of model (masked language model for `madlib`, summarization for `summarize`) and raises an error if it isn't.

---

## madlib — Masked Language Model Fill

Fill `[MASK]` tokens using ModernBERT's masked language modeling capability. The model predicts contextually appropriate words for each mask position.

### Signature

```nushell
"text with [MASK] tokens" | madlib <prompt> [--top-k <int>] [--verbose]
```

### Flags

| Argument / Flag | Short | Description |
|------|-------|-------------|
| `<prompt>` | | Name of the prompt to use (required; must be an MLM prompt) |
| `--top-k` | `-k` | Number of predictions per mask (default: 1) |
| `--verbose` | `-v` | Return full predictions record instead of filled text |

### Examples

**Basic fill:**
```nushell
"The capital of France is [MASK]." | madlib "fill-blanks"
# Output: "The capital of France is Paris."
```

**Multiple masks:**
```nushell
"I need to [MASK] the [MASK] before tomorrow" | madlib "fill-blanks"
# Output: "I need to finish the report before tomorrow"
```

**Verbose output with top-k:**
```nushell
"The [MASK] is very [MASK]" | madlib "fill-blanks" --top-k 3 --verbose
# Output:
# {
#   filled_text: "The weather is very nice",
#   predictions: [
#     {
#       position: 1,
#       candidates: [
#         { token: "weather", score: 0.82 },
#         { token: "food", score: 0.11 },
#         { token: "view", score: 0.04 }
#       ]
#     },
#     {
#       position: 4,
#       candidates: [
#         { token: "nice", score: 0.65 },
#         { token: "good", score: 0.22 },
#         { token: "cold", score: 0.08 }
#       ]
#     }
#   ]
# }
```

### Use Cases

1. **Dynamic template generation:**
   ```nushell
   let template = "Dear [MASK], Thank you for your [MASK]."
   $template | madlib "fill-blanks"
   ```

2. **Context-aware word selection:**
   ```nushell
   let action = $in.bindings.action
   let context = $"Based on the user's request to ($action), the next step is to [MASK]."
   $context | madlib "fill-blanks"
   ```

3. **Generate variations:**
   ```nushell
   "The [MASK] solution would be" | madlib "fill-blanks" --top-k 5 --verbose | get predictions.0.candidates
   ```

### Requirements

The conduit deployment must have the MLM model enabled (`MLM_ENABLED=true` on the conduit service). This is an operator setting, not something a task sets.

---

## summarize — Text Summarization

Compress text into concise summaries using a T5 model fine-tuned on the SAMSum dialogue dataset. Optimized for conversational content but works on any text.

### Signature

```nushell
$text | summarize <prompt> [--max-length <int>] [--min-length <int>]
```

### Flags

| Argument / Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `<prompt>` | | | Name of the prompt to use (required; must be a summarization prompt) |
| `--max-length` | `-m` | 150 | Maximum summary length in tokens |
| `--min-length` | `-n` | 20 | Minimum summary length in tokens |

### Input Types

The command accepts multiple input types:

| Input Type | Behavior |
|------------|----------|
| String | Used directly |
| List | Elements joined with newlines |
| Record | Fields formatted as "key: value" lines |

### Examples

**Basic summarization:**
```nushell
"Alice: Hi! How are you?\nBob: Great, thanks for asking!\nAlice: Want to grab lunch?\nBob: Sure, noon works." | summarize "short-summary"
# Output: "Alice and Bob agree to meet for lunch at noon."
```

**With length constraints:**
```nushell
$in.bindings.transcript | summarize "short-summary" --max-length 50
```

**Summarize a list of answers:**
```nushell
$in.bindings.feedback_items | summarize "short-summary"
# List elements are joined with newlines before summarizing
```

**Summarize a record:**
```nushell
{ speaker: "Alice", content: "Hello there!", mood: "friendly" } | summarize "short-summary"
# Converts to: "speaker: Alice\ncontent: Hello there!\nmood: friendly"
# Then summarizes
```

### Use Cases

1. **Compress user input for LLM context:**
   ```nushell
   let compressed = ($in.bindings.background | summarize "short-summary" --max-length 200)
   { context: $compressed } | prompt send "analyze"
   ```

2. **Summarize a conversation held in a binding:**
   ```nushell
   let history = ($in.bindings.messages | each { |m| $"($m.role): ($m.content)" } | str join "\n")
   let summary = ($history | summarize "short-summary")
   ```

3. **Return a summary as the task's output:**
   ```nushell
   let summary = ($in.bindings.responses | summarize "short-summary")
   { payload: { summary: $summary }, signals: { chars: ($summary | str length) } }
   ```

### Requirements

The conduit deployment must have summarization enabled (`SUMMARIZATION_ENABLED=true` on the conduit service). This is an operator setting, not something a task sets.

---

## json-schema — Schema Inference

Infer a JSON Schema (draft-07) from any Nushell value. This command runs locally without requiring the conduit service.

### Signature

```nushell
$data | json-schema [--title <string>] [--required-all]
```

### Flags

| Flag | Short | Description |
|------|-------|-------------|
| `--title` | `-t` | Add a title field to the root schema |
| `--required-all` | `-r` | Mark all object properties as required |

### Type Mappings

| Nushell Type | JSON Schema Type |
|--------------|------------------|
| `nothing` | `null` |
| `bool` | `boolean` |
| `int` | `integer` |
| `float` | `number` |
| `string` | `string` |
| `list` | `array` (items inferred from first element) |
| `record` | `object` (properties inferred recursively) |
| `date` | `string` (ISO format) |
| `duration` | `integer` (nanoseconds) |
| `filesize` | `integer` (bytes) |
| `binary` | `string` (base64 encoded) |

### Examples

**Simple record:**
```nushell
{ name: "test", age: 30 } | json-schema
# Output:
# {
#   type: "object",
#   properties: {
#     name: { type: "string" },
#     age: { type: "integer" }
#   }
# }
```

**With title and required:**
```nushell
{ id: 1, active: true } | json-schema --title "User" --required-all
# Output:
# {
#   title: "User",
#   type: "object",
#   properties: {
#     id: { type: "integer" },
#     active: { type: "boolean" }
#   },
#   required: ["active", "id"]
# }
```

**Array schema:**
```nushell
[1, 2, 3] | json-schema
# Output:
# {
#   type: "array",
#   items: { type: "integer" }
# }
```

**Nested objects:**
```nushell
{
    user: {
        name: "Alice",
        roles: ["admin", "user"]
    }
} | json-schema
# Output:
# {
#   type: "object",
#   properties: {
#     user: {
#       type: "object",
#       properties: {
#         name: { type: "string" },
#         roles: {
#           type: "array",
#           items: { type: "string" }
#         }
#       }
#     }
#   }
# }
```

### Use Cases

1. **Report the shape of an output in signals:**
   ```nushell
   let result = ($in.bindings.records | where active)
   { payload: $result, signals: { schema: ($result | json-schema --title "TaskOutput") } }
   ```

2. **Check structure consistency against an earlier step's output:**
   ```nushell
   let expected_schema = ($in.bindings.reference_rows | json-schema)
   let actual_schema = ($in.bindings.new_rows | json-schema)
   if $expected_schema != $actual_schema {
       error make { msg: "Schema mismatch" }
   }
   ```

3. **Generate API documentation:**
   ```nushell
   let request_schema = ($sample_request | json-schema --title "Request" --required-all)
   let response_schema = ($sample_response | json-schema --title "Response")
   ```

---

## Error Handling

A conduit-backed command raises an error when its input is empty, when the named prompt is missing or configured for the wrong kind of model, or when the conduit call fails (for example, the model is not enabled on the conduit). Like any Nushell error, it fails the task attempt and the message is stored in the attempt's `error_detail`. A failure inside the conduit call is classed as `transient`.

Let the error stop the task. If you want to add context, catch it and raise a new one:

```nushell
let summary = try {
    $in.bindings.transcript | summarize "short-summary"
} catch {|err|
    error make { msg: $"summarize-transcript: summarization failed: ($err.msg)" }
}
{ payload: { summary: $summary }, signals: {} }
```

---

## Command Reference Table

| Command | Input | Output | Conduit Required |
|---------|-------|--------|------------------|
| `madlib "<prompt>"` | String with `[MASK]` | String or Record | Yes (MLM) |
| `summarize "<prompt>"` | String, List, Record | String | Yes (Summarization) |
| `json-schema` | Any | Record (schema) | No |
