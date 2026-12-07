use std::time::Duration;

use async_trait::async_trait;

use forge_core::{CoreError, Result};

use crate::{
    anthropic::AnthropicClient,
    gemini::GeminiClient,
    openai::OpenAiCompatible,
    provider::{ProviderKind, default_base_url},
    types::{CompletionRequest, CompletionResponse, DeltaSender, Executor, ExecutorCaps},
};

pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(format!("laravel-forge-ai/{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

enum Inner {
    OpenAi(OpenAiCompatible),
    Anthropic(AnthropicClient),
    Gemini(GeminiClient),
}

/// A ready-to-use executor for one provider endpoint and one model.
pub struct ProviderClient {
    kind: ProviderKind,
    inner: Inner,
}

impl ProviderClient {
    pub fn new(kind: ProviderKind, base_url: Option<&str>, api_key: Option<&str>) -> Result<Self> {
        let base_url = base_url
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| default_base_url(kind).to_string());

        if base_url.is_empty() {
            return Err(CoreError::Invalid(
                "a base URL is required for custom OpenAI-compatible providers".into(),
            ));
        }

        let api_key = api_key
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string);

        if kind.requires_key() && api_key.is_none() {
            return Err(CoreError::Invalid(format!(
                "{} requires an API key",
                kind.label()
            )));
        }

        let inner = match kind {
            ProviderKind::Anthropic => {
                Inner::Anthropic(AnthropicClient::new(base_url, api_key.unwrap_or_default()))
            }
            ProviderKind::Gemini => {
                Inner::Gemini(GeminiClient::new(base_url, api_key.unwrap_or_default()))
            }
            _ => Inner::OpenAi(OpenAiCompatible::new(base_url, api_key, kind)),
        };

        Ok(Self { kind, inner })
    }

    pub fn kind(&self) -> ProviderKind {
        self.kind
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        match &self.inner {
            Inner::OpenAi(client) => client.list_models().await,
            Inner::Anthropic(client) => client.list_models().await,
            Inner::Gemini(client) => client.list_models().await,
        }
    }
}

#[async_trait]
impl Executor for ProviderClient {
    async fn complete(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse> {
        match &self.inner {
            Inner::OpenAi(client) => client.complete(request, deltas).await,
            Inner::Anthropic(client) => client.complete(request, deltas).await,
            Inner::Gemini(client) => client.complete(request, deltas).await,
        }
    }

    fn caps(&self) -> ExecutorCaps {
        match &self.inner {
            Inner::OpenAi(client) => client.caps(),
            Inner::Anthropic(client) => client.caps(),
            Inner::Gemini(client) => client.caps(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_openai_without_a_key() {
        let error = ProviderClient::new(ProviderKind::OpenAi, None, None)
            .err()
            .expect("no key");
        assert!(error.to_string().contains("API key"));
    }

    #[test]
    fn rejects_custom_provider_without_a_base_url() {
        let error = ProviderClient::new(ProviderKind::CustomOpenAi, None, Some("k"))
            .err()
            .expect("no url");
        assert!(error.to_string().contains("base URL"));
    }

    #[test]
    fn allows_ollama_without_a_key() {
        let client = ProviderClient::new(ProviderKind::Ollama, None, None).expect("ollama");
        assert_eq!(client.kind(), ProviderKind::Ollama);
    }

    #[test]
    fn accepts_an_explicit_base_url() {
        let client = ProviderClient::new(
            ProviderKind::CustomOpenAi,
            Some("http://127.0.0.1:8080/v1"),
            Some("k"),
        )
        .expect("custom");
        assert_eq!(client.kind(), ProviderKind::CustomOpenAi);
    }
}
