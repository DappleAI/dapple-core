mod anthropic;
#[cfg(feature = "candle")]
mod mistral;
mod mistralrs_backend;
mod stub;

pub use anthropic::AnthropicBackend;
#[cfg(feature = "candle")]
pub use mistral::{MistralBackend, MistralConfig};
pub use mistralrs_backend::{MistralRsBackend, MistralRsConfig};
pub use stub::StubBackend;

use crate::error::ConduitError;
use crate::service::model::ModelConfig;
use crate::service::template::RenderedPrompt;
use async_trait::async_trait;
use futures::Stream;
use serde::{Deserialize, Serialize};
use std::pin::Pin;

/// A single item yielded by an LLM backend stream.
///
/// Real streaming backends emit a sequence of [`StreamChunk::Token`] text deltas
/// followed by exactly one [`StreamChunk::Final`] carrying the usage metadata once
/// the provider reports it at stream-end. The usage is delivered AT THE END of the
/// stream — it is not known up front. Backends that cannot report real counts still
/// emit a trailing `Final` with `UsageMetadata::default()` so consumers have a single,
/// uniform contract.
#[derive(Debug, Clone)]
pub enum StreamChunk {
    /// A text delta from the assistant.
    Token(String),
    /// The final usage metadata, yielded once at stream-end.
    Final(UsageMetadata),
}

/// Type alias for an LLM backend stream.
///
/// Yields [`StreamChunk::Token`] text deltas, then a single trailing
/// [`StreamChunk::Final`] with usage metadata.
pub type TokenStream = Pin<Box<dyn Stream<Item = Result<StreamChunk, ConduitError>> + Send>>;

/// Token usage metadata delivered at stream-end via [`StreamChunk::Final`].
///
/// Backends that report real provider counts (e.g. Anthropic via rig-native
/// streaming) populate every field. Truly streaming backends without provider
/// counts may leave fields as `None`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageMetadata {
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    /// Provider-reported input tokens (may differ from our count due to caching, etc.)
    pub provider_input_tokens: Option<u32>,
    /// Provider-reported output tokens
    pub provider_output_tokens: Option<u32>,
    /// The model ID string as reported by the provider
    pub model_id: Option<String>,
}

/// Trait for LLM backends
#[async_trait]
pub trait LlmBackend: Send + Sync {
    /// Execute a rendered prompt and return a stream of [`StreamChunk`]s.
    ///
    /// The stream yields token deltas as [`StreamChunk::Token`], then a single
    /// trailing [`StreamChunk::Final`] carrying usage metadata once it is known
    /// at stream-end. The prompt handler uses the real counts when present,
    /// falling back to estimation otherwise.
    async fn execute_streaming(
        &self,
        prompt: &RenderedPrompt,
        model: &ModelConfig,
    ) -> Result<TokenStream, ConduitError>;

    /// Check if this backend can handle the given model config
    fn supports(&self, model: &ModelConfig) -> bool;

    /// Eagerly initialize heavy resources (model weights, etc.).
    /// Default is a no-op. Backends with expensive lazy init should override.
    async fn warmup(&self) -> Result<(), ConduitError> {
        Ok(())
    }
}

/// Configuration for LLM service backends
#[derive(Debug, Clone, Default)]
pub struct LlmConfig {
    pub anthropic_api_key: Option<String>,
    pub anthropic_default_model: Option<String>,
    /// Hugging Face download token. Selects the legacy Candle backend when that
    /// is compiled in; on its own it does not make a model available.
    pub hf_token: Option<String>,
    /// mistral.rs GGUF model repo (e.g. "bartowski/Mistral-7B-Instruct-v0.3-GGUF")
    /// When set, registers MistralRsBackend instead of legacy Candle backend
    pub mistralrs_model_id: Option<String>,
    /// `LLM_BACKEND=stub`: when no real backend is configured, answer prompts
    /// from the stub backend instead of failing. For trying Dapple Core
    /// offline (the Docker quick start sets it); a configured key still wins.
    pub stub_fallback: bool,
}

impl LlmConfig {
    /// Load configuration from environment variables
    pub fn from_env() -> Self {
        Self {
            anthropic_api_key: non_blank(std::env::var("ANTHROPIC_API_KEY").ok()),
            anthropic_default_model: non_blank(std::env::var("ANTHROPIC_DEFAULT_MODEL").ok()),
            hf_token: non_blank(std::env::var("HF_TOKEN").ok()),
            mistralrs_model_id: non_blank(std::env::var("MISTRALRS_MODEL_ID").ok()),
            stub_fallback: std::env::var("LLM_BACKEND")
                .map(|v| v.eq_ignore_ascii_case("stub"))
                .unwrap_or(false),
        }
    }

    /// Check if any real backend is configured
    pub fn has_any_backend(&self) -> bool {
        self.anthropic_api_key.is_some() || self.mistralrs_model_id.is_some() || self.uses_candle()
    }

    /// Whether [`LlmService::new`] registers the legacy Candle backend. Model
    /// selection must agree with it: a model with no registered backend fails.
    pub fn uses_candle(&self) -> bool {
        cfg!(feature = "candle") && self.mistralrs_model_id.is_none() && self.hf_token.is_some()
    }
}

/// Treat a blank variable (`HF_TOKEN=` in an env file) as unset.
fn non_blank(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

/// LLM service for executing prompts
/// Routes requests to appropriate backends based on engine configuration
pub struct LlmService {
    backends: Vec<Box<dyn LlmBackend>>,
    stub: StubBackend,
    /// Answer every model from the stub, not just the `stub` lineage.
    stub_answers_all: bool,
}

impl LlmService {
    /// Create a new LLM service with configured backends
    pub fn new(config: &LlmConfig) -> Self {
        let mut backends: Vec<Box<dyn LlmBackend>> = Vec::new();

        // Add Anthropic backend if API key is available
        if let Some(api_key) = &config.anthropic_api_key {
            log::info!("Anthropic backend configured");
            backends.push(Box::new(AnthropicBackend::new(api_key.clone())));
        }

        // Add local LLM backend: prefer mistral.rs (GGUF) over legacy Candle
        if config.mistralrs_model_id.is_some() {
            log::info!("mistral.rs backend configured (lazy-loaded)");
            backends.push(Box::new(MistralRsBackend::from_env()));
        }
        #[cfg(feature = "candle")]
        if config.uses_candle() {
            log::info!("Mistral Candle backend configured (lazy-loaded)");
            backends.push(Box::new(MistralBackend::from_env()));
        }

        // LLM_BACKEND=stub only applies when no real backend is configured.
        let stub_answers_all = config.stub_fallback && backends.is_empty();

        Self {
            backends,
            stub: StubBackend::new(),
            stub_answers_all,
        }
    }

    /// Create a stub-only LLM service for testing
    pub fn new_stub() -> Self {
        Self {
            backends: Vec::new(),
            stub: StubBackend::new(),
            stub_answers_all: true,
        }
    }

    /// The backend that runs `model`.
    ///
    /// An inference profile can name a model this deployment has no backend for.
    /// That is an error, not a stub answer: the stub echoes the prompt, which a
    /// step would record as a successful result.
    pub fn backend_for(&self, model: &ModelConfig) -> Result<&dyn LlmBackend, ConduitError> {
        if let Some(backend) = self.backends.iter().find(|b| b.supports(model)) {
            return Ok(backend.as_ref());
        }
        if self.stub.supports(model) {
            return Ok(&self.stub);
        }
        if self.stub_answers_all {
            log::warn!(
                "No backend for model {} / {} @ {}, answering from the stub model",
                model.lineage_key,
                model.tier,
                model.provider_key
            );
            return Ok(&self.stub);
        }
        Err(ConduitError::NoBackendConfigured(format!(
            "No LLM backend configured for model {} / {} @ {}, which the prompt's inference \
             profile selects. Set ANTHROPIC_API_KEY for Claude models or MISTRALRS_MODEL_ID for \
             local models, or change the profile.",
            model.lineage_key, model.tier, model.provider_key
        )))
    }

    /// Execute a rendered prompt and return a stream of [`StreamChunk`]s
    pub async fn execute_streaming(
        &self,
        prompt: &RenderedPrompt,
        model: &ModelConfig,
    ) -> Result<TokenStream, ConduitError> {
        self.backend_for(model)?
            .execute_streaming(prompt, model)
            .await
    }

    /// Eagerly initialize all backends that have heavy startup costs.
    pub async fn warmup(&self) {
        for backend in &self.backends {
            if let Err(e) = backend.warmup().await {
                log::error!("Backend warmup failed: {}", e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{non_blank, LlmConfig, LlmService};
    use crate::error::ConduitError;
    use crate::service::model::ModelConfig;
    use axum::response::IntoResponse;

    fn model(lineage_key: &str, provider_key: &str) -> ModelConfig {
        ModelConfig {
            lineage_key: lineage_key.into(),
            provider_key: provider_key.into(),
            ..ModelConfig::default()
        }
    }

    /// An inference profile can name Claude on a deployment with no key. That
    /// must fail, and the reason must reach the caller, not only the log.
    #[tokio::test]
    async fn model_without_a_backend_fails_with_the_reason() {
        let service = LlmService::new(&LlmConfig::default());
        let err = service
            .backend_for(&model("claude-4-6", "anthropic"))
            .err()
            .expect("no backend");
        assert!(matches!(err, ConduitError::NoBackendConfigured(_)));

        let response = err.into_response();
        assert_eq!(response.status(), 503);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let message = body["error"].as_str().unwrap();
        assert!(message.contains("claude-4-6"), "{message}");
        assert!(message.contains("ANTHROPIC_API_KEY"), "{message}");
        assert_eq!(body["retryable"], false);
    }

    #[test]
    fn stub_setting_answers_any_model_when_nothing_else_is_configured() {
        let service = LlmService::new(&LlmConfig {
            stub_fallback: true,
            ..LlmConfig::default()
        });
        assert!(service
            .backend_for(&model("claude-4-6", "anthropic"))
            .is_ok());
    }

    /// The Docker quick start always sets LLM_BACKEND=stub, so a real key has to
    /// switch the stub off for other models too.
    #[test]
    fn stub_setting_is_ignored_once_a_real_backend_is_configured() {
        let service = LlmService::new(&LlmConfig {
            anthropic_api_key: Some("test-key".into()),
            stub_fallback: true,
            ..LlmConfig::default()
        });
        assert!(service
            .backend_for(&model("claude-4-6", "anthropic"))
            .is_ok());
        assert!(service
            .backend_for(&model("mistral", "self-hosted"))
            .is_err());
    }

    #[test]
    fn stub_model_can_be_selected_by_name() {
        let service = LlmService::new(&LlmConfig::default());
        assert!(service.backend_for(&ModelConfig::default()).is_ok());
    }

    #[test]
    fn blank_variables_count_as_unset() {
        assert_eq!(non_blank(None), None);
        assert_eq!(non_blank(Some("".into())), None);
        assert_eq!(non_blank(Some("  ".into())), None);
        assert_eq!(non_blank(Some("key".into())), Some("key".into()));
    }
}
