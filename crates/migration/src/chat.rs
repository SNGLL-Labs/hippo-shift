use forge_ai::{CompletionRequest, Executor, Message, Usage, types::extract_json};
use forge_core::{CoreError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanPatch {
    pub payload: Value,
    pub explanation: String,
    pub model: String,
    pub usage: Usage,
}

/// Asks the configured planner model for a full revised plan. The result is
/// validated structurally; nothing is persisted until the caller stores a new
/// plan version.
pub async fn refine_plan(
    executor: &dyn Executor,
    model: &str,
    current: &Value,
    instruction: &str,
) -> Result<PlanPatch> {
    let system = include_str!("../../../prompts/planner.md");
    let current_text = serde_json::to_string_pretty(current)
        .map_err(|error| CoreError::Other(format!("serializing the plan: {error}")))?;

    let request = CompletionRequest::new(
        model,
        vec![
            Message::system(system),
            Message::user(format!(
                "Current plan:\n{current_text}\n\nRequested change:\n{instruction}"
            )),
        ],
    )
    .with_temperature(0.1)
    .with_max_tokens(8192)
    .with_schema(plan_schema());

    let response = executor.complete(request, None).await?;
    let value = extract_json(&response.text)
        .ok_or_else(|| CoreError::Invalid("the planner did not return JSON".into()))?;

    let payload = value.get("plan").cloned().unwrap_or_else(|| value.clone());
    validate_plan(&payload)?;

    let explanation = value
        .get("explanation")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .unwrap_or("Plan updated.")
        .to_string();

    Ok(PlanPatch {
        payload,
        explanation,
        model: response.model,
        usage: response.usage,
    })
}

/// Structural validation. A plan must keep phases and tasks so the progress
/// model has real weights to work with.
pub fn validate_plan(payload: &Value) -> Result<()> {
    let phases = payload
        .get("phases")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::Invalid("plan must contain a phases array".into()))?;

    if phases.is_empty() || phases.len() > 32 {
        return Err(CoreError::Invalid(format!(
            "plan must contain between 1 and 32 phases, found {}",
            phases.len()
        )));
    }

    for (index, phase) in phases.iter().enumerate() {
        let label = format!("phase {}", index + 1);

        phase
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| CoreError::Invalid(format!("{label} has no name")))?;

        phase
            .get("weight")
            .and_then(Value::as_f64)
            .filter(|weight| *weight > 0.0)
            .ok_or_else(|| CoreError::Invalid(format!("{label} has no positive weight")))?;

        let tasks = phase
            .get("tasks")
            .and_then(Value::as_array)
            .ok_or_else(|| CoreError::Invalid(format!("{label} has no tasks array")))?;

        if tasks.is_empty() {
            return Err(CoreError::Invalid(format!("{label} has no tasks")));
        }

        for (task_index, task) in tasks.iter().enumerate() {
            for field in ["kind", "title"] {
                task.get(field)
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| {
                        CoreError::Invalid(format!(
                            "{label}, task {} has no {field}",
                            task_index + 1
                        ))
                    })?;
            }
        }
    }

    Ok(())
}

fn plan_schema() -> Value {
    json!({
        "type": "object",
        "required": ["explanation", "plan"],
        "properties": {
            "explanation": { "type": "string" },
            "plan": {
                "type": "object",
                "required": ["phases"],
                "properties": {
                    "phases": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "required": ["name", "weight", "tasks"],
                            "properties": {
                                "name": { "type": "string" },
                                "weight": { "type": "number" },
                                "tasks": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "required": ["kind", "title"],
                                        "properties": {
                                            "kind": { "type": "string" },
                                            "title": { "type": "string" },
                                            "source_file": { "type": "string" },
                                            "target_files": {
                                                "type": "array",
                                                "items": { "type": "string" }
                                            },
                                            "complexity": { "type": "string" },
                                            "risk": { "type": "string" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use forge_ai::{CompletionResponse, DeltaSender, ExecutorCaps};

    use super::*;

    struct FakeExecutor {
        text: String,
    }

    #[async_trait]
    impl Executor for FakeExecutor {
        async fn complete(
            &self,
            _request: CompletionRequest,
            _deltas: Option<DeltaSender>,
        ) -> Result<CompletionResponse> {
            Ok(CompletionResponse {
                text: self.text.clone(),
                model: "fake-model".into(),
                usage: Usage {
                    input_tokens: 10,
                    output_tokens: 20,
                },
            })
        }

        fn caps(&self) -> ExecutorCaps {
            ExecutorCaps {
                structured_output: true,
                streaming: false,
                tools: false,
            }
        }
    }

    fn valid_plan() -> Value {
        json!({
            "explanation": "Moved validation after models.",
            "plan": {
                "phases": [
                    {
                        "name": "Preparation",
                        "weight": 4,
                        "tasks": [{ "kind": "scaffold", "title": "Create the app" }]
                    }
                ]
            }
        })
    }

    #[tokio::test]
    async fn returns_a_validated_plan_and_explanation() {
        let executor = FakeExecutor {
            text: valid_plan().to_string(),
        };
        let patch = refine_plan(&executor, "fake-model", &json!({"phases": []}), "reorder")
            .await
            .expect("patch");
        assert_eq!(patch.explanation, "Moved validation after models.");
        assert_eq!(patch.model, "fake-model");
        assert_eq!(patch.usage.input_tokens, 10);
        assert!(validate_plan(&patch.payload).is_ok());
    }

    #[tokio::test]
    async fn rejects_non_json_answers() {
        let executor = FakeExecutor {
            text: "I think the plan is fine.".into(),
        };
        let error = refine_plan(&executor, "m", &json!({}), "x")
            .await
            .expect_err("no json");
        assert!(error.to_string().contains("JSON"));
    }

    #[test]
    fn rejects_plans_without_tasks_or_weights() {
        assert!(validate_plan(&json!({"phases": []})).is_err());
        assert!(
            validate_plan(&json!({"phases": [{"name": "A", "weight": 0, "tasks": [{"kind": "x", "title": "y"}]}]}))
                .is_err()
        );
        assert!(
            validate_plan(&json!({"phases": [{"name": "A", "weight": 1, "tasks": []}]})).is_err()
        );
        assert!(
            validate_plan(
                &json!({"phases": [{"name": "A", "weight": 1, "tasks": [{"kind": "x"}]}]})
            )
            .is_err()
        );
    }
}
