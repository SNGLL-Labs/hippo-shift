use std::sync::LazyLock;

use regex::Regex;

static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----")
                .expect("valid private key pattern"),
            "[REDACTED PRIVATE KEY]",
        ),
        (
            Regex::new(r"sk-[A-Za-z0-9_\-]{16,}").expect("valid openai key pattern"),
            "sk-[REDACTED]",
        ),
        (
            Regex::new(r"ghp_[A-Za-z0-9]{20,}").expect("valid github token pattern"),
            "ghp_[REDACTED]",
        ),
        (
            Regex::new(r"AIza[0-9A-Za-z_\-]{30,}").expect("valid google key pattern"),
            "AIza[REDACTED]",
        ),
        (
            Regex::new(r"eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}")
                .expect("valid jwt pattern"),
            "[REDACTED JWT]",
        ),
        (
            Regex::new(r#"(?i)(api[_-]?key|access[_-]?token|auth[_-]?token|secret|password|passwd)(\s*[:=]\s*)['"]?[A-Za-z0-9_\-\./+=]{8,}"#)
                .expect("valid assignment pattern"),
            "$1$2[REDACTED]",
        ),
        (
            Regex::new(r"(?i)(://[^:/\s]+:)([^@\s]+)(@)").expect("valid url credential pattern"),
            "$1[REDACTED]$3",
        ),
    ]
});

/// Removes credentials from strings before they reach logs, prompts, reports
/// or the database.
#[derive(Debug, Default, Clone, Copy)]
pub struct SecretScrubber;

impl SecretScrubber {
    pub fn scrub(&self, input: &str) -> String {
        let mut output = input.to_string();
        for (pattern, replacement) in RULES.iter() {
            output = pattern.replace_all(&output, *replacement).into_owned();
        }
        output
    }

    pub fn scrub_json(&self, value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::String(text) => serde_json::Value::String(self.scrub(text)),
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(|item| self.scrub_json(item)).collect())
            }
            serde_json::Value::Object(map) => serde_json::Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), self.scrub_json(value)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_assignments_and_tokens() {
        let scrubber = SecretScrubber;
        let input = "OPENAI_API_KEY=sk-proj-abcdefghijklmnopqrstuvwx\npassword: hunter2hunter2";
        let output = scrubber.scrub(input);
        assert!(!output.contains("sk-proj-abcdefghijklmnopqrstuvwx"));
        assert!(!output.contains("hunter2hunter2"));
        assert!(output.contains("[REDACTED]"));
    }

    #[test]
    fn redacts_pem_blocks_and_url_credentials() {
        let scrubber = SecretScrubber;
        let pem = "-----BEGIN RSA PRIVATE KEY-----\nMIIE...\n-----END RSA PRIVATE KEY-----";
        assert_eq!(scrubber.scrub(pem), "[REDACTED PRIVATE KEY]");
        assert!(
            scrubber
                .scrub("postgres://admin:s3cret@db/app")
                .contains("[REDACTED]")
        );
    }

    #[test]
    fn leaves_normal_text_untouched() {
        let scrubber = SecretScrubber;
        let input = "The controller returns a JSON resource with 42 items.";
        assert_eq!(scrubber.scrub(input), input);
    }
}
