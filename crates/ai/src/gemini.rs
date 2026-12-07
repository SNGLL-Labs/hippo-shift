use async_trait::async_trait;
use serde_json::{Value, json};

use forge_core::{CoreError, Result};

use crate::{
    openai::check_status,
    types::{
        CompletionRequest, CompletionResponse, DeltaSender, Executor, ExecutorCaps, Role, Usage,
    },
};

pub struct GeminiClient {
    pub base_url: String,
    pub api_key: String,
    pub http: reqwest::Client,
}

impl GeminiClient {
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

    pub async fn list_models(&self) -> Result<Vec<String>> {
        let response = self
            .http
            .get(self.endpoint("models"))
            .header("x-goog-api-key", &self.api_key)
            .send()
            .await
            .map_err(|error| CoreError::Other(format!("listing models: {error}")))?;

        let value = check_status(response, "listing Gemini models").await?;
        let models = value
            .get("models")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("name").and_then(Value::as_str))
                    .map(|name| name.trim_start_matches("models/").to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(models)
    }
}

pub fn gemini_body(request: &CompletionRequest) -> Value {
    let system = request
        .messages
        .iter()
        .filter(|message| message.role == Role::System)
        .map(|message| message.content.clone())
        .collect::<Vec<_>>()
        .join("\n\n");

    let contents: Vec<Value> = request
        .messages
        .iter()
        .filter(|message| message.role != Role::System)
        .map(|message| {
            json!({
                "role": if message.role == Role::Assistant { "model" } else { "user" },
                "parts": [{ "text": message.content }],
            })
        })
        .collect();

    let mut generation = json!({
        "temperature": request.temperature,
        "maxOutputTokens": request.max_tokens,
    });

    if let Some(schema) = &request.json_schema {
        generation["responseMimeType"] = json!("application/json");
        generation["responseSchema"] = schema.clone();
    }

    let mut body = json!({
        "contents": contents,
        "generationConfig": generation,
    });

    if !system.is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
    }

    body
}

pub fn parse_gemini_response(value: &Value, fallback_model: &str) -> Result<CompletionResponse> {
    let candidate = value
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
        .ok_or_else(|| CoreError::Other("Gemini returned no candidates".into()))?;

    let text = candidate
        .get("content")
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();

    let usage = value
        .get("usageMetadata")
        .map(|usage| Usage {
            input_tokens: usage
                .get("promptTokenCount")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            output_tokens: usage
                .get("candidatesTokenCount")
                .and_then(Value::as_i64)
                .unwrap_or(0),
        })
        .unwrap_or_default();

    let model = value
        .get("modelVersion")
        .and_then(Value::as_str)
        .unwrap_or(fallback_model)
        .to_string();

    Ok(CompletionResponse { text, model, usage })
}

#[async_trait]
impl Executor for GeminiClient {
    async fn complete(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse> {
        let body = gemini_body(&request);
        let response = self
            .http
            .post(self.endpoint(&format!("models/{}:generateContent", request.model)))
            .header("x-goog-api-key", &self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|error| CoreError::Other(format!("calling Gemini: {error}")))?;

        let value = check_status(response, "Gemini generateContent").await?;
        let completion = parse_gemini_response(&value, &request.model)?;

        if let Some(sender) = &deltas {
            let _ = sender.send(completion.text.clone());
        }

        Ok(completion)
    }

    fn caps(&self) -> ExecutorCaps {
        ExecutorCaps {
            structured_output: true,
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
    fn builds_contents_and_generation_config() {
        let request = CompletionRequest::new(
            "gemini-2.0-flash",
            vec![Message::system("be nice"), Message::user("hello")],
        )
        .with_max_tokens(512);
        let body = gemini_body(&request);
        assert_eq!(body["contents"][0]["role"], "user");
        assert_eq!(body["contents"][0]["parts"][0]["text"], "hello");
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "be nice");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 512);
    }

    #[test]
    fn requests_json_when_a_schema_is_present() {
        let request = CompletionRequest::new("gemini-2.0-flash", vec![Message::user("hi")])
            .with_schema(json!({"type": "object"}));
        let body = gemini_body(&request);
        assert_eq!(
            body["generationConfig"]["responseMimeType"],
            "application/json"
        );
        assert_eq!(body["generationConfig"]["responseSchema"]["type"], "object");
    }

    #[test]
    fn parses_parts_and_usage() {
        let value = json!({
            "modelVersion": "gemini-2.0-flash",
            "candidates": [{ "content": { "parts": [{ "text": "hello " }, { "text": "world" }] } }],
            "usageMetadata": { "promptTokenCount": 5, "candidatesTokenCount": 2 }
        });
        let response = parse_gemini_response(&value, "fallback").expect("response");
        assert_eq!(response.text, "hello world");
        assert_eq!(response.usage.input_tokens, 5);
        assert_eq!(response.usage.output_tokens, 2);
    }
}
