use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Value, json};

use forge_core::{CoreError, Result, redact::SecretScrubber};

use crate::{
    provider::ProviderKind,
    sse::{openai_delta, openai_usage},
    types::{CompletionRequest, CompletionResponse, DeltaSender, Executor, ExecutorCaps, Usage},
};

pub struct OpenAiCompatible {
    pub base_url: String,
    pub api_key: Option<String>,
    pub kind: ProviderKind,
    pub http: reqwest::Client,
}

impl OpenAiCompatible {
    pub fn new(base_url: impl Into<String>, api_key: Option<String>, kind: ProviderKind) -> Self {
        Self {
            base_url: base_url.into(),
            api_key,
            kind,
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

    fn request(&self, path: &str) -> reqwest::RequestBuilder {
        let builder = self.http.post(self.endpoint(path));
        match &self.api_key {
            Some(key) if !key.trim().is_empty() => builder.bearer_auth(key),
            _ => builder,
        }
    }

    pub async fn list_models(&self) -> Result<Vec<String>> {
        let response = self
            .http
            .get(self.endpoint("models"))
            .bearer_auth(self.api_key.clone().unwrap_or_default())
            .send()
            .await
            .map_err(|error| CoreError::Other(format!("listing models: {error}")))?;

        let value = check_status(response, "listing models").await?;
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

/// Builds the chat completions body. Pure so it can be asserted in tests.
pub fn openai_body(kind: ProviderKind, request: &CompletionRequest, stream: bool) -> Value {
    let messages: Vec<Value> = request
        .messages
        .iter()
        .map(|message| {
            json!({
                "role": message.role.as_str(),
                "content": message.content,
            })
        })
        .collect();

    let mut body = json!({
        "model": request.model,
        "messages": messages,
        "temperature": request.temperature,
        "max_tokens": request.max_tokens,
    });

    if stream {
        body["stream"] = json!(true);
        body["stream_options"] = json!({ "include_usage": true });
    }

    if let Some(schema) = &request.json_schema {
        // Ollama's OpenAI-compatible endpoint does not accept json_schema yet.
        if kind != ProviderKind::Ollama {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {
                    "name": "forge_result",
                    "strict": true,
                    "schema": schema,
                }
            });
        }
    }

    body
}

pub fn parse_openai_response(value: &Value, fallback_model: &str) -> Result<CompletionResponse> {
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or_else(|| CoreError::Other("provider returned no choices".into()))?;

    let text = choice
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    if text.is_empty() {
        let refusal = choice
            .get("message")
            .and_then(|message| message.get("refusal"))
            .and_then(Value::as_str);
        if let Some(refusal) = refusal {
            return Err(CoreError::Other(format!("model refused: {refusal}")));
        }
    }

    let usage = value
        .get("usage")
        .map(|usage| Usage {
            input_tokens: usage
                .get("prompt_tokens")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            output_tokens: usage
                .get("completion_tokens")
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
impl Executor for OpenAiCompatible {
    async fn complete(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse> {
        if deltas.is_some() {
            self.stream(request, deltas).await
        } else {
            let body = openai_body(self.kind, &request, false);
            let response = self
                .request("chat/completions")
                .json(&body)
                .send()
                .await
                .map_err(|error| CoreError::Other(format!("calling provider: {error}")))?;
            let value = check_status(response, "chat completion").await?;
            parse_openai_response(&value, &request.model)
        }
    }

    fn caps(&self) -> ExecutorCaps {
        ExecutorCaps {
            structured_output: self.kind != ProviderKind::Ollama,
            streaming: true,
            tools: false,
        }
    }
}

impl OpenAiCompatible {
    async fn stream(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse> {
        let body = openai_body(self.kind, &request, true);
        let response = self
            .request("chat/completions")
            .json(&body)
            .send()
            .await
            .map_err(|error| CoreError::Other(format!("calling provider: {error}")))?;

        if !response.status().is_success() {
            let value = check_status(response, "streaming chat completion").await?;
            return parse_openai_response(&value, &request.model);
        }

        let mut stream = response.bytes_stream();
        let mut buffer = String::new();
        let mut text = String::new();
        let mut usage = Usage::default();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk
                .map_err(|error| CoreError::Other(format!("reading provider stream: {error}")))?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(position) = buffer.find('\n') {
                let line: String = buffer.drain(..=position).collect();
                let line = line.trim_end_matches(['\r', '\n']);
                if let Some(delta) = openai_delta(line) {
                    text.push_str(&delta);
                    if let Some(sender) = &deltas {
                        let _ = sender.send(delta);
                    }
                }
                if let Some(received) = openai_usage(line) {
                    usage = received;
                }
            }
        }

        if !buffer.trim().is_empty() {
            if let Some(delta) = openai_delta(&buffer) {
                text.push_str(&delta);
                if let Some(sender) = &deltas {
                    let _ = sender.send(delta);
                }
            }
        }

        Ok(CompletionResponse {
            text,
            model: request.model,
            usage,
        })
    }
}

pub(crate) async fn check_status(response: reqwest::Response, context: &str) -> Result<Value> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| CoreError::Other(format!("{context}: reading response: {error}")))?;

    if !status.is_success() {
        let scrubbed = SecretScrubber.scrub(&text);
        return Err(CoreError::Other(format!(
            "{context} failed with {status}: {}",
            truncate(&scrubbed, 600)
        )));
    }

    serde_json::from_str(&text)
        .map_err(|error| CoreError::Other(format!("{context}: invalid JSON response: {error}")))
}

pub(crate) fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Message, Role};

    #[test]
    fn body_contains_messages_temperature_and_schema() {
        let request = CompletionRequest::new(
            "gpt-4o-mini",
            vec![Message::system("be terse"), Message::user("hello")],
        )
        .with_temperature(0.1)
        .with_max_tokens(256)
        .with_schema(json!({"type": "object"}));

        let body = openai_body(ProviderKind::OpenAi, &request, false);
        assert_eq!(body["model"], "gpt-4o-mini");
        assert_eq!(body["messages"][0]["role"], Role::System.as_str());
        assert_eq!(body["temperature"], 0.1);
        assert_eq!(body["max_tokens"], 256);
        assert_eq!(body["response_format"]["type"], "json_schema");
        assert!(body.get("stream").is_none());
    }

    #[test]
    fn ollama_never_gets_a_json_schema_response_format() {
        let request = CompletionRequest::new("llama3", vec![Message::user("hi")])
            .with_schema(json!({"type": "object"}));
        let body = openai_body(ProviderKind::Ollama, &request, false);
        assert!(body.get("response_format").is_none());
    }

    #[test]
    fn stream_body_requests_usage() {
        let request = CompletionRequest::new("gpt-4o-mini", vec![Message::user("hi")]);
        let body = openai_body(ProviderKind::OpenAi, &request, true);
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
    }

    #[test]
    fn parses_text_model_and_usage() {
        let value = json!({
            "model": "gpt-4o-mini-2026",
            "choices": [{ "message": { "content": "{\"ok\":true}" } }],
            "usage": { "prompt_tokens": 11, "completion_tokens": 7 }
        });
        let response = parse_openai_response(&value, "fallback").expect("response");
        assert_eq!(response.text, "{\"ok\":true}");
        assert_eq!(response.model, "gpt-4o-mini-2026");
        assert_eq!(response.usage.input_tokens, 11);
        assert_eq!(response.usage.output_tokens, 7);
    }

    #[test]
    fn surfaces_refusals() {
        let value = json!({
            "choices": [{ "message": { "content": null, "refusal": "cannot help" } }]
        });
        let error = parse_openai_response(&value, "m").expect_err("refusal");
        assert!(error.to_string().contains("cannot help"));
    }

    #[test]
    fn rejects_responses_without_choices() {
        let error = parse_openai_response(&json!({"choices": []}), "m").expect_err("empty");
        assert!(error.to_string().contains("no choices"));
    }
}
