use forge_core::domain::ValidationVerdict;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Value,
}

impl NormalizedResponse {
    pub fn json(status: u16, body: Value) -> Self {
        Self {
            status,
            content_type: Some("application/json".to_string()),
            body,
        }
    }
}

/// Rules for differences that are legitimate (timestamps, generated ids) or
/// explicitly accepted by the reviewer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Normalization {
    pub volatile_keys: Vec<String>,
    pub accepted_paths: Vec<String>,
    pub ignore_body: bool,
}

impl Normalization {
    pub fn ignoring_keys(mut self, keys: &[&str]) -> Self {
        self.volatile_keys
            .extend(keys.iter().map(|key| (*key).to_string()));
        self
    }

    pub fn accepting(mut self, paths: &[&str]) -> Self {
        self.accepted_paths
            .extend(paths.iter().map(|path| (*path).to_string()));
        self
    }

    pub fn without_body(mut self) -> Self {
        self.ignore_body = true;
        self
    }

    fn normalized(&self, value: &Value) -> Value {
        if self.ignore_body {
            return Value::Null;
        }
        strip_keys(value, &self.volatile_keys)
    }

    fn accepts(&self, path: &str) -> bool {
        self.accepted_paths.iter().any(|accepted| {
            path == accepted
                || path.starts_with(&format!("{accepted}."))
                || path.starts_with(&format!("{accepted}["))
        })
    }
}

fn strip_keys(value: &Value, keys: &[String]) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| {
                    !keys
                        .iter()
                        .any(|volatile| volatile.as_str() == key.as_str())
                })
                .map(|(key, value)| (key.clone(), strip_keys(value, keys)))
                .collect(),
        ),
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| strip_keys(item, keys)).collect())
        }
        other => other.clone(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Difference {
    pub path: String,
    pub expected: String,
    pub actual: String,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comparison {
    pub verdict: ValidationVerdict,
    pub differences: Vec<Difference>,
}

pub fn compare(
    expected: &NormalizedResponse,
    actual: &NormalizedResponse,
    normalization: &Normalization,
) -> Comparison {
    let mut differences = Vec::new();

    if expected.status != actual.status {
        differences.push(Difference {
            path: "$status".to_string(),
            expected: expected.status.to_string(),
            actual: actual.status.to_string(),
            accepted: false,
        });
    }

    if let (Some(expected_type), Some(actual_type)) = (
        media_type(&expected.content_type),
        media_type(&actual.content_type),
    ) {
        if expected_type != actual_type {
            differences.push(Difference {
                path: "$content-type".to_string(),
                expected: expected_type,
                actual: actual_type,
                accepted: false,
            });
        }
    }

    if !normalization.ignore_body {
        diff_values(
            "$",
            &normalization.normalized(&expected.body),
            &normalization.normalized(&actual.body),
            &mut differences,
        );
    }

    for difference in &mut differences {
        difference.accepted = normalization.accepts(&difference.path);
    }

    let has_rejected = differences.iter().any(|difference| !difference.accepted);
    let has_accepted = differences.iter().any(|difference| difference.accepted);

    let verdict = if has_rejected {
        ValidationVerdict::Mismatch
    } else if has_accepted {
        ValidationVerdict::AcceptedDifference
    } else {
        ValidationVerdict::Equivalent
    };

    Comparison {
        verdict,
        differences,
    }
}

fn media_type(content_type: &Option<String>) -> Option<String> {
    content_type.as_ref().map(|value| {
        value
            .split(';')
            .next()
            .unwrap_or(value)
            .trim()
            .to_ascii_lowercase()
    })
}

fn diff_values(path: &str, expected: &Value, actual: &Value, out: &mut Vec<Difference>) {
    match (expected, actual) {
        (Value::Object(expected_map), Value::Object(actual_map)) => {
            let mut keys: Vec<&String> = expected_map.keys().chain(actual_map.keys()).collect();
            keys.sort();
            keys.dedup();

            for key in keys {
                let child = format!("{path}.{key}");
                match (expected_map.get(key), actual_map.get(key)) {
                    (Some(expected_value), Some(actual_value)) => {
                        diff_values(&child, expected_value, actual_value, out);
                    }
                    (Some(expected_value), None) => out.push(Difference {
                        path: child,
                        expected: expected_value.to_string(),
                        actual: "<missing>".to_string(),
                        accepted: false,
                    }),
                    (None, Some(actual_value)) => out.push(Difference {
                        path: child,
                        expected: "<missing>".to_string(),
                        actual: actual_value.to_string(),
                        accepted: false,
                    }),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(expected_items), Value::Array(actual_items)) => {
            if expected_items.len() != actual_items.len() {
                out.push(Difference {
                    path: path.to_string(),
                    expected: format!("{} items", expected_items.len()),
                    actual: format!("{} items", actual_items.len()),
                    accepted: false,
                });
            }
            for (index, (expected_value, actual_value)) in
                expected_items.iter().zip(actual_items.iter()).enumerate()
            {
                diff_values(
                    &format!("{path}[{index}]"),
                    expected_value,
                    actual_value,
                    out,
                );
            }
        }
        _ if expected != actual => out.push(Difference {
            path: path.to_string(),
            expected: expected.to_string(),
            actual: actual.to_string(),
            accepted: false,
        }),
        _ => {}
    }
}

pub fn error_envelope(status: u16, message: &str) -> NormalizedResponse {
    NormalizedResponse::json(status, json!({ "message": message }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_responses_are_equivalent() {
        let expected = NormalizedResponse::json(200, json!({"id": 1, "title": "Hello"}));
        let comparison = compare(&expected, &expected, &Normalization::default());
        assert_eq!(comparison.verdict, ValidationVerdict::Equivalent);
        assert!(comparison.differences.is_empty());
    }

    #[test]
    fn status_differences_are_never_hidden() {
        let expected = NormalizedResponse::json(200, json!({}));
        let actual = NormalizedResponse::json(404, json!({}));
        let comparison = compare(&expected, &actual, &Normalization::default());
        assert_eq!(comparison.verdict, ValidationVerdict::Mismatch);
        assert!(
            comparison
                .differences
                .iter()
                .any(|item| item.path == "$status")
        );
    }

    #[test]
    fn volatile_keys_are_normalized() {
        let expected = NormalizedResponse::json(
            200,
            json!({"id": 1, "created_at": "2026-01-01T00:00:00Z", "title": "a"}),
        );
        let actual = NormalizedResponse::json(
            200,
            json!({"id": 2, "created_at": "2026-06-01T00:00:00Z", "title": "a"}),
        );
        let normalization = Normalization::default().ignoring_keys(&["id", "created_at"]);
        let comparison = compare(&expected, &actual, &normalization);
        assert_eq!(comparison.verdict, ValidationVerdict::Equivalent);
    }

    #[test]
    fn nested_differences_report_the_json_pointer() {
        let expected = NormalizedResponse::json(200, json!({"post": {"title": "a"}}));
        let actual = NormalizedResponse::json(200, json!({"post": {"title": "b"}}));
        let comparison = compare(&expected, &actual, &Normalization::default());
        assert_eq!(comparison.verdict, ValidationVerdict::Mismatch);
        assert_eq!(comparison.differences[0].path, "$.post.title");
    }

    #[test]
    fn explicitly_accepted_paths_are_reported_but_not_rejected() {
        let expected = NormalizedResponse::json(200, json!({"token": "abc"}));
        let actual = NormalizedResponse::json(200, json!({"token": "xyz"}));
        let normalization = Normalization::default().accepting(&["$.token"]);
        let comparison = compare(&expected, &actual, &normalization);
        assert_eq!(comparison.verdict, ValidationVerdict::AcceptedDifference);
        assert!(comparison.differences[0].accepted);
    }

    #[test]
    fn content_type_parameters_are_ignored() {
        let expected = NormalizedResponse {
            status: 200,
            content_type: Some("application/json; charset=utf-8".into()),
            body: json!({}),
        };
        let actual = NormalizedResponse {
            status: 200,
            content_type: Some("application/json".into()),
            body: json!({}),
        };
        assert_eq!(
            compare(&expected, &actual, &Normalization::default()).verdict,
            ValidationVerdict::Equivalent
        );
    }

    #[test]
    fn missing_fields_are_reported() {
        let expected = NormalizedResponse::json(200, json!({"a": 1, "b": 2}));
        let actual = NormalizedResponse::json(200, json!({"a": 1}));
        let comparison = compare(&expected, &actual, &Normalization::default());
        assert!(comparison.differences.iter().any(|item| item.path == "$.b"));
    }
}
