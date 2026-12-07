use serde_json::Value;

use crate::types::Usage;

fn payload(line: &str) -> Option<&str> {
    let line = line.trim();
    let data = line.strip_prefix("data:")?.trim();
    if data.is_empty() || data == "[DONE]" {
        return None;
    }
    Some(data)
}

/// Text delta from one line of an OpenAI-compatible SSE stream.
pub fn openai_delta(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(payload(line)?).ok()?;
    let content = value
        .get("choices")?
        .get(0)?
        .get("delta")?
        .get("content")?
        .as_str()?;
    (!content.is_empty()).then(|| content.to_string())
}

/// Usage block from the final OpenAI-compatible stream chunk.
pub fn openai_usage(line: &str) -> Option<Usage> {
    let value: Value = serde_json::from_str(payload(line)?).ok()?;
    let usage = value.get("usage")?;
    Some(Usage {
        input_tokens: usage
            .get("prompt_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        output_tokens: usage
            .get("completion_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_deltas() {
        let line = r#"data: {"choices":[{"delta":{"content":"Hello"}}]}"#;
        assert_eq!(openai_delta(line).as_deref(), Some("Hello"));
    }

    #[test]
    fn ignores_done_empty_and_non_data_lines() {
        assert!(openai_delta("data: [DONE]").is_none());
        assert!(openai_delta(": keep-alive").is_none());
        assert!(openai_delta(r#"data: {"choices":[{"delta":{}}]}"#).is_none());
    }

    #[test]
    fn reads_usage_chunk() {
        let line = r#"data: {"usage":{"prompt_tokens":12,"completion_tokens":34}}"#;
        let usage = openai_usage(line).expect("usage");
        assert_eq!(usage.input_tokens, 12);
        assert_eq!(usage.output_tokens, 34);
    }
}
