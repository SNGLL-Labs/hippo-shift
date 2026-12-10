use serde::{Deserialize, Serialize};

use forge_core::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAi,
    OpenRouter,
    DeepSeek,
    Meta,
    Ollama,
    Anthropic,
    Gemini,
    CustomOpenAi,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 8] = [
        ProviderKind::OpenAi,
        ProviderKind::OpenRouter,
        ProviderKind::DeepSeek,
        ProviderKind::Meta,
        ProviderKind::Ollama,
        ProviderKind::Anthropic,
        ProviderKind::Gemini,
        ProviderKind::CustomOpenAi,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "openai",
            ProviderKind::OpenRouter => "openrouter",
            ProviderKind::DeepSeek => "deepseek",
            ProviderKind::Meta => "meta",
            ProviderKind::Ollama => "ollama",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Gemini => "gemini",
            ProviderKind::CustomOpenAi => "custom_openai",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Result<Self, CoreError> {
        ProviderKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| CoreError::Invalid(format!("unknown provider kind: {value}")))
    }

    pub fn is_openai_compatible(self) -> bool {
        matches!(
            self,
            ProviderKind::OpenAi
                | ProviderKind::OpenRouter
                | ProviderKind::DeepSeek
                | ProviderKind::Meta
                | ProviderKind::Ollama
                | ProviderKind::CustomOpenAi
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "OpenAI",
            ProviderKind::OpenRouter => "OpenRouter",
            ProviderKind::DeepSeek => "DeepSeek",
            ProviderKind::Meta => "Meta AI",
            ProviderKind::Ollama => "Ollama",
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::Gemini => "Google Gemini",
            ProviderKind::CustomOpenAi => "Custom (OpenAI-compatible)",
        }
    }

    /// Whether the provider needs an API key at all.
    pub fn requires_key(self) -> bool {
        !matches!(self, ProviderKind::Ollama)
    }
}

pub fn default_base_url(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAi => "https://api.openai.com/v1",
        ProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
        ProviderKind::DeepSeek => "https://api.deepseek.com/v1",
        ProviderKind::Meta => "https://api.meta.ai/v1",
        ProviderKind::Ollama => "http://127.0.0.1:11434/v1",
        ProviderKind::Anthropic => "https://api.anthropic.com/v1",
        ProviderKind::Gemini => "https://generativelanguage.googleapis.com/v1beta",
        ProviderKind::CustomOpenAi => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_kind_names() {
        for kind in ProviderKind::ALL {
            assert_eq!(ProviderKind::from_str(kind.as_str()).unwrap(), kind);
        }
    }

    #[test]
    fn direct_deepseek_and_meta_are_available() {
        assert_eq!(
            default_base_url(ProviderKind::DeepSeek),
            "https://api.deepseek.com/v1"
        );
        assert_eq!(
            default_base_url(ProviderKind::Meta),
            "https://api.meta.ai/v1"
        );
        assert!(ProviderKind::Meta.is_openai_compatible());
        assert!(ProviderKind::Meta.requires_key());
        assert_eq!(ProviderKind::Meta.label(), "Meta AI");
    }

    #[test]
    fn ollama_needs_no_key_and_is_openai_compatible() {
        assert!(!ProviderKind::Ollama.requires_key());
        assert!(ProviderKind::Ollama.is_openai_compatible());
        assert!(!ProviderKind::Gemini.is_openai_compatible());
    }

    #[test]
    fn rejects_unknown_kind() {
        assert!(ProviderKind::from_str("nope").is_err());
    }
}
