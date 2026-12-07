# LLM Backends

> **Audience:** Backend Developers · Platform Engineers

The conduit supports multiple LLM backends, selected based on `lineage_key` and `provider_key` in the model configuration.

## Available Backends

| Backend | `lineage_key` / `provider_key` | Description | Requirements |
|---------|-------------------------------|-------------|--------------|
| Anthropic | `claude-3-5`, `claude-4-6` / `anthropic` | Claude models via API | `ANTHROPIC_API_KEY` |
| mistral.rs | `mistral`, `local` / `self-hosted` | Local inference on the CPU | `MISTRALRS_MODEL_ID` |
| Candle (legacy) | `mistral`, `local` / `self-hosted` | Local inference on CPU or GPU | A build with the `candle`, `cuda` or `metal` feature, plus `HF_TOKEN` |
| Stub | `stub` | Echo backend for testing | None. `LLM_BACKEND=stub` makes it answer every model when no real backend is configured |

## Backend Selection

The `LlmService` iterates through registered backends and selects the first one that supports the model configuration:

```rust
self.backend_for(&model)?.execute_streaming(&prompt, &model).await
```

If no backend supports the model, for example when an inference profile names Claude and `ANTHROPIC_API_KEY` isn't set, the prompt fails with a 503 that names the model and the settings to use. It isn't retried. The stub answers only if the model is `stub`, or if `LLM_BACKEND=stub` is set and no real backend is configured.

## Anthropic Backend

Uses Claude models via the Anthropic API with rig-core.

### Configuration

```
# Required environment
ANTHROPIC_API_KEY=sk-ant-...
```

### Supported Models

- `claude-sonnet-4-5-*` (Claude 4.6 Sonnet)
- `claude-4-opus-*`
- `claude-4-sonnet-*`
- `claude-3-5-sonnet-*`
- `claude-3-5-haiku-*`

## Local Backends

### mistral.rs

Runs a pre-quantized GGUF model in the conduit process with [mistral.rs](https://github.com/EricLBuehler/mistral.rs). It is always compiled in, and turned on by setting `MISTRALRS_MODEL_ID`:

```
# Required environment
MISTRALRS_MODEL_ID=bartowski/Mistral-7B-Instruct-v0.3-GGUF

# Optional, shown with their defaults
MISTRALRS_GGUF_FILE=Mistral-7B-Instruct-v0.3-Q4_K_M.gguf
MISTRALRS_TOK_MODEL_ID=mistralai/Mistral-7B-Instruct-v0.3

# For gated models
HF_TOKEN=hf_...
```

The default model is about 4 GB and is downloaded when the conduit first starts. To download it ahead of time, run `dapple-prompt-conduit prefetch` with the same variables. Inference runs on the CPU only.

### Candle (legacy)

The older backend, and the only one with GPU support. It is used when the conduit is built with the `candle` feature (or `cuda` or `metal`, which include it), `HF_TOKEN` is set and `MISTRALRS_MODEL_ID` is not:

```bash
HF_TOKEN=hf_... cargo run -p dapple-prompt-conduit --features metal
```

| Variable | Default | Description |
|----------|---------|-------------|
| `MISTRAL_MODEL_ID` | `mistralai/Mistral-7B-Instruct-v0.3` | Hugging Face model ID |
| `MISTRAL_REVISION` | (none) | Model revision |
| `MISTRAL_DEVICE` | `cuda:0` or `metal` if built with that feature, else `cpu` | Device |
| `MISTRAL_DTYPE` | `f16` | `f16`, `bf16` or `f32` |
| `MISTRAL_MAX_CONTEXT` | `8192` | Maximum context length |

These variables have no effect on mistral.rs.

## Stub Backend

Echoes input for testing. It answers when the model is `stub`, or for any model when `LLM_BACKEND=stub` is set and no real backend is configured.

```json
{
  "lineage_key": "stub",
  "provider_key": "stub"
}
```

The stub backend is useful for:
- Unit testing without API costs
- Development without credentials
- CI/CD pipelines

## Model Configuration

### ModelConfig Structure

```rust
pub struct ModelConfig {
    pub lineage_key: String,     // "claude-3-5", "vits", "flan-t5"
    pub provider_key: String,    // "anthropic", "self-hosted"
    pub tier: String,            // "sonnet", "ljspeech"
    pub release: Option<String>, // "20241022", "v0.1"
    pub variant_id: Option<Uuid>,
    pub priority: i32,

    // Sampling parameters (optional)
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub top_k: Option<usize>,
    pub max_tokens: Option<usize>,
}
```

### Lineage-Aware Routing

The Anthropic backend's `map_model()` function uses both `lineage_key` and `tier` to disambiguate models like "sonnet" that exist across multiple lineages. For example, `("claude-4-6", "sonnet")` maps to `claude-sonnet-4-5-20250929`, while bare `"sonnet"` defaults to `claude-3-5-sonnet-20241022`. See [Model Taxonomy](./model-taxonomy.md#anthropic-backend) for the full mapping table.

### Resolution Hierarchy

1. **InferenceProfile** — Prompt-to-model mapping assigned to the journey
2. **Environment default** — With no profile config: Anthropic if its key is set, then local Mistral if it is configured, then the stub if `LLM_BACKEND=stub`. Otherwise the prompt fails

See [Model Taxonomy](./model-taxonomy.md) for the full resolution chain.

## Adding a New Backend

1. Create `src/service/llm/{backend}.rs`
2. Implement `LlmBackend` trait:
   - `supports(&self, model: &ModelConfig) -> bool`
   - `execute_streaming(&self, prompt: &RenderedPrompt, model: &ModelConfig) -> Result<TokenStream>`
3. Register in `LlmService::new()` in `src/service/llm/mod.rs`
4. Add feature flags to `Cargo.toml` if needed (e.g., `cuda`, `metal`)

## Environment Variables Summary

| Variable | Default | Description |
|----------|---------|-------------|
| `ANTHROPIC_API_KEY` | (none) | Enable Anthropic backend |
| `MISTRALRS_MODEL_ID` | (none) | Enable local inference with mistral.rs: a Hugging Face GGUF repo, such as `bartowski/Mistral-7B-Instruct-v0.3-GGUF` |
| `MISTRALRS_GGUF_FILE` | `Mistral-7B-Instruct-v0.3-Q4_K_M.gguf` | GGUF file in that repo |
| `MISTRALRS_TOK_MODEL_ID` | `mistralai/Mistral-7B-Instruct-v0.3` | Source of the tokenizer and chat template |
| `LLM_BACKEND` | (none) | `stub` answers from the stub model when no real model is configured |
| `HF_TOKEN` | (none) | HuggingFace token for gated models |
