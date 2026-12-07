# Environment Variables

> **Audience:** Prompt Engineers · Developers · Agents

This document covers two things: what a Task can expect from its environment (nothing), and the environment variables that configure the Dapple Core services themselves.

---

<!-- ANCHOR: runtime-env-vars -->
## Tasks Get No Environment Variables

A Task has no environment variables to read. Everything it needs arrives in `$in`, and everything it produces leaves in the record it returns:

```nushell
# Inputs come from $in.bindings, keyed by value-slot name.
let name = ($in.bindings.name | str trim)

# Outputs go in payload; diagnostics go in signals.
{
    payload: { greeting: $"Hello, ($name)!" }
    signals: { greeted: true }
}
```

| You might look for | Where it actually is |
|--------------------|----------------------|
| The user's answers | `$in.bindings.<slot>` |
| Outputs of earlier steps and stages | `$in.bindings.<slot>`, once their step has bound them |
| The previous task's output in the same step | Merged into `$in` (the top-level keys of its payload) |
| A place to write output files | None. Return data in `payload`; produce files as assets with a built-in command such as `document render` |
| Model, provider and sampling settings | The guide's `:::inference_profile` blocks, resolved by the conduit when the task calls `prompt send` |
| Identifiers of the current playbook, stage, step or task | Not given to the script. Use the API to see which dispatch and task attempt ran |

Tasks also cannot reach outside the engine: a script that calls an external command is rejected when it is parsed, no plugins are loaded, and each run starts with a fresh environment, so changes to `$env` don't carry over. The engine uses the environment internally to give its own built-in commands (such as `prompt send`) their context; that is not part of the task contract, and scripts should not read it.

The Task section of the Core Execution Model has the full task contract, and Artifacts & Files covers where outputs go.
<!-- ANCHOR_END: runtime-env-vars -->

---

<!-- ANCHOR: service-env-vars -->
## Service Environment Variables

These variables configure the Dapple Core services. Operators set them on the API, flow and conduit deployments; guide authors never set them.

### Core

| Variable | Used by | Description |
|----------|---------|-------------|
| `DAPPLE_PROMPT_DATABASE_URL` | API, flow, conduit | PostgreSQL connection string. Required. |
| `DAPPLE_PROMPT_CONDUIT_URL` | API, flow | URL of the conduit service. When unset, guide search and embedding generation are disabled. |
| `DAPPLE_PROMPT_API_URL` | Flow, conduit | URL the flow runner and the conduit use to call the API. |
| `RUST_LOG` | All | Log level (`info`, `debug`, ...). At `debug`, the flow runner logs the `$in` keys each task received. |
| `SQLX_OFFLINE` | Builds | Set to `true` to build against the committed query cache instead of a live database. |

### Model backends (conduit)

| Variable | Description |
|----------|-------------|
| `ANTHROPIC_API_KEY` | Enables the Anthropic backend. |
| `LLM_BACKEND` | Set to `stub` to answer prompts from a stub model, which echoes the prompt, when no model key is set. For trying Dapple Core offline; without it, a prompt with no model fails. |
| `MISTRALRS_MODEL_ID` | Enables local inference on the CPU with mistral.rs. Set it to a Hugging Face GGUF repo, such as `bartowski/Mistral-7B-Instruct-v0.3-GGUF`. |
| `MISTRALRS_GGUF_FILE` | GGUF file in that repo (default `Mistral-7B-Instruct-v0.3-Q4_K_M.gguf`). |
| `MISTRALRS_TOK_MODEL_ID` | Model to take the tokenizer and chat template from (default `mistralai/Mistral-7B-Instruct-v0.3`). |
| `HF_TOKEN` | Hugging Face token for gated models. |

### Embeddings (conduit)

| Variable | Description |
|----------|-------------|
| `EMBEDDING_ENABLED` | Set to `true` to enable the embedding service (default `false`). |
| `EMBEDDING_MODEL_ID` | Hugging Face model ID (default `lightonai/modernbert-embed-large`). |

### API surfaces

| Variable | Description |
|----------|-------------|
| `DAPPLE_PROMPT_API_SIGNING_KEY` | JWT signing key for the internal API. |
| `DAPPLE_PROMPT_EXTERNAL_API_SIGNING_KEY` | JWT signing key for the external API. Must differ from the internal key; the external API refuses to start without it. |
| `DAPPLE_PROMPT_EXTERNAL_API_PORT` | Listener port for the external API (default `8081`). |
| `EXTERNAL_JWT_EXPIRY_SECS` | Lifetime of external API JWTs, in seconds (default `3600`). |
<!-- ANCHOR_END: service-env-vars -->
