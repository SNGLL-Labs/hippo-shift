use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use forge_core::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub temperature: f64,
    pub max_tokens: u32,
    /// JSON Schema for the expected answer. Providers that support structured
    /// output will enforce it; the caller still validates the result.
    pub json_schema: Option<serde_json::Value>,
}

impl CompletionRequest {
    pub fn new(model: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            messages,
            temperature: 0.2,
            max_tokens: 4096,
            json_schema: None,
        }
    }

    pub fn with_schema(mut self, schema: serde_json::Value) -> Self {
        self.json_schema = Some(schema);
        self
    }

    pub fn with_temperature(mut self, temperature: f64) -> Self {
        self.temperature = temperature;
        self
    }

    pub fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    pub fn system_and_user(system: impl Into<String>, user: impl Into<String>) -> Vec<Message> {
        vec![Message::system(system), Message::user(user)]
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: i64,
    pub output_tokens: i64,
}

impl Usage {
    pub fn total(&self) -> i64 {
        self.input_tokens + self.output_tokens
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionResponse {
    pub text: String,
    pub model: String,
    pub usage: Usage,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ExecutorCaps {
    pub structured_output: bool,
    pub streaming: bool,
    pub tools: bool,
}

pub type DeltaSender = tokio::sync::mpsc::UnboundedSender<String>;

/// Everything that can produce a completion: a direct provider client today, an
/// ACP agent later.
#[async_trait]
pub trait Executor: Send + Sync {
    async fn complete(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse>;

    fn caps(&self) -> ExecutorCaps;
}

/// Extracts the first JSON object or array from a model response that may wrap
/// it in prose or fenced code blocks. Returns `None` when no JSON is present.
pub fn extract_json(text: &str) -> Option<serde_json::Value> {
    let trimmed = text.trim();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        return Some(value);
    }

    let fenced = trimmed
        .split("```")
        .find(|chunk| chunk.trim_start().starts_with('{') || chunk.trim_start().starts_with('['));
    if let Some(chunk) = fenced {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(chunk.trim()) {
            return Some(value);
        }
    }

    let start = trimmed.find(['{', '['])?;
    let end = trimmed.rfind(['}', ']'])?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(&trimmed[start..=end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_plain_json() {
        let value = extract_json(r#"{"a":1}"#).expect("json");
        assert_eq!(value["a"], 1);
    }

    #[test]
    fn extracts_fenced_json() {
        let text = "Here is the plan:\n```json\n{\"phases\": []}\n```\nDone.";
        let value = extract_json(text).expect("json");
        assert!(value.get("phases").is_some());
    }

    #[test]
    fn extracts_embedded_json_without_fence() {
        let text = "Result: {\"ok\": true} end";
        let value = extract_json(text).expect("json");
        assert_eq!(value["ok"], true);
    }

    #[test]
    fn returns_none_for_prose() {
        assert!(extract_json("no structured output here").is_none());
    }
}
