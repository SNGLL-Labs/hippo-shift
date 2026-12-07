use async_trait::async_trait;
use serde_json::{Value, json};

use forge_core::{CoreError, Result};

use crate::{
    openai::check_status,
    types::{
        CompletionRequest, CompletionResponse, DeltaSender, Executor, ExecutorCaps, Role, Usage,
    },
};

pub struct AnthropicClient {
    pub base_url: String,
    pub api_key: String,
    pub http: reqwest::Client,
}

impl AnthropicClient {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
            http: super::client::http_client(),
        }
    }

    fn endpoint(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }

    fn with_headers(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        builder
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        let response = self
            .with_headers(self.http.get(self.endpoint("models")))
            .send()
            .await
            .map_err(|error| CoreError::Other(format!("listing models: {error}")))?;
        let value = check_status(response, "listing Anthropic models").await?;
        let models = value
            .get("data")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("id").and_then(Value::as_str))
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(models)
    }
}

pub fn anthropic_body(request: &CompletionRequest) -> Value {
    let system = request
        .messages
        .iter()
        .filter(|message| message.role == Role::System)
        .map(|message| message.content.clone())
        .collect::<Vec<_>>()
        .join("\n\n");

    let messages: Vec<Value> = request
        .messages
        .iter()
        .filter(|message| message.role != Role::System)
        .map(|message| {
            json!({
                "role": if message.role == Role::Assistant { "assistant" } else { "user" },
                "content": message.content,
            })
        })
        .collect();

    let mut system_text = system;

    if let Some(schema) = &request.json_schema {
        let instruction = format!(
            "Respond with a single JSON value that conforms to this JSON Schema and nothing else:\n{schema}"
        );
        system_text = if system_text.is_empty() {
            instruction
        } else {
            format!("{system_text}\n\n{instruction}")
        };
    }

    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "temperature": request.temperature,
        "messages": messages,
    });

    if !system_text.is_empty() {
        body["system"] = json!(system_text);
    }

    body
}

pub fn parse_anthropic_response(value: &Value, fallback_model: &str) -> Result<CompletionResponse> {
    let content = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::Other("Anthropic response has no content blocks".into()))?;

    let text = content
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("");

    let usage = value
        .get("usage")
        .map(|usage| Usage {
            input_tokens: usage
                .get("input_tokens")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            output_tokens: usage
                .get("output_tokens")
                .and_then(Value::as_i64)
                .unwrap_or(0),
        })
        .unwrap_or_default();

    let model = value
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or(fallback_model)
        .to_string();

    Ok(CompletionResponse { text, model, usage })
}

#[async_trait]
impl Executor for AnthropicClient {
    async fn complete(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse> {
        let body = anthropic_body(&request);
        let response = self
            .with_headers(self.http.post(self.endpoint("messages")))
            .json(&body)
            .send()
            .await
            .map_err(|error| CoreError::Other(format!("calling Anthropic: {error}")))?;

        let value = check_status(response, "Anthropic message").await?;
        let completion = parse_anthropic_response(&value, &request.model)?;

        if let Some(sender) = &deltas {
            let _ = sender.send(completion.text.clone());
        }

        Ok(completion)
    }

    fn caps(&self) -> ExecutorCaps {
        ExecutorCaps {
            structured_output: false,
            streaming: false,
            tools: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Message;

    #[test]
    fn hoists_system_messages_and_keeps_turns() {
        let request = CompletionRequest::new(
            "claude-sonnet",
            vec![
                Message::system("be precise"),
                Message::user("hi"),
                Message::assistant("hello"),
            ],
        );
        let body = anthropic_body(&request);
        assert_eq!(body["system"], "be precise");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["max_tokens"], 4096);
    }

    #[test]
    fn appends_schema_instructions_to_the_system_prompt() {
        let request = CompletionRequest::new("claude-sonnet", vec![Message::user("hi")])
            .with_schema(json!({"type": "object"}));
        let body = anthropic_body(&request);
        let system = body["system"].as_str().expect("system");
        assert!(system.contains("JSON Schema"));
    }

    #[test]
    fn parses_text_blocks_and_usage() {
        let value = json!({
            "model": "claude-sonnet",
            "content": [
                { "type": "text", "text": "{\"a\":" },
                { "type": "tool_use" },
                { "type": "text", "text": "1}" }
            ],
            "usage": { "input_tokens": 9, "output_tokens": 4 }
        });
        let response = parse_anthropic_response(&value, "fallback").expect("response");
        assert_eq!(response.text, "{\"a\":1}");
        assert_eq!(response.usage.input_tokens, 9);
        assert_eq!(response.usage.output_tokens, 4);
    }
}
