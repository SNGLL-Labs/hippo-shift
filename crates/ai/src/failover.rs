use std::sync::Arc;

use async_trait::async_trait;

use forge_core::{CoreError, Result};

use crate::types::{
    CompletionRequest, CompletionResponse, DeltaSender, Executor, ExecutorCaps, Message,
};

/// One ordered attempt in a provider or sub-agent chain.
#[derive(Clone)]
pub struct FallbackAttempt {
    pub label: String,
    pub model: String,
    pub executor: Arc<dyn Executor>,
    pub system_prompt: Option<String>,
}

impl FallbackAttempt {
    pub fn new(
        label: impl Into<String>,
        model: impl Into<String>,
        executor: Arc<dyn Executor>,
    ) -> Self {
        Self {
            label: label.into(),
            model: model.into(),
            executor,
            system_prompt: None,
        }
    }

    pub fn with_system_prompt(mut self, prompt: impl Into<String>) -> Self {
        let prompt = prompt.into();
        if !prompt.trim().is_empty() {
            self.system_prompt = Some(prompt);
        }
        self
    }
}

/// Executes the first attempt, falling over to the next when one fails.
///
/// With a single attempt, streamed deltas are passed through unchanged. With a
/// chain, attempts are buffered so a partially streamed failure never leaks
/// into the UI; the winning answer is emitted as one delta.
pub struct FallbackExecutor {
    attempts: Vec<FallbackAttempt>,
}

impl FallbackExecutor {
    pub fn new(attempts: Vec<FallbackAttempt>) -> Self {
        Self { attempts }
    }

    pub fn labels(&self) -> Vec<String> {
        self.attempts
            .iter()
            .map(|attempt| attempt.label.clone())
            .collect()
    }

    pub fn models(&self) -> Vec<String> {
        self.attempts
            .iter()
            .map(|attempt| attempt.model.clone())
            .collect()
    }

    pub fn first_model(&self) -> Option<&str> {
        self.attempts.first().map(|attempt| attempt.model.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.attempts.is_empty()
    }

    fn request_for(
        &self,
        request: &CompletionRequest,
        attempt: &FallbackAttempt,
    ) -> CompletionRequest {
        let mut request = request.clone();
        request.model = attempt.model.clone();
        if let Some(prompt) = &attempt.system_prompt {
            let mut messages = Vec::with_capacity(request.messages.len() + 1);
            messages.push(Message::system(prompt.clone()));
            messages.extend(request.messages);
            request.messages = messages;
        }
        request
    }
}

#[async_trait]
impl Executor for FallbackExecutor {
    async fn complete(
        &self,
        request: CompletionRequest,
        deltas: Option<DeltaSender>,
    ) -> Result<CompletionResponse> {
        if self.attempts.is_empty() {
            return Err(CoreError::Invalid(
                "no provider or sub-agent is configured for this purpose".into(),
            ));
        }

        let single = self.attempts.len() == 1;
        let mut failures = Vec::new();

        for (index, attempt) in self.attempts.iter().enumerate() {
            let attempt_request = self.request_for(&request, attempt);
            let attempt_deltas = if single { deltas.clone() } else { None };
            match attempt
                .executor
                .complete(attempt_request, attempt_deltas)
                .await
            {
                Ok(response) => {
                    if !single && let Some(sender) = &deltas {
                        let _ = sender.send(response.text.clone());
                    }
                    return Ok(response);
                }
                Err(error) => {
                    failures.push(format!("{}: {error}", attempt.label));
                    if index + 1 == self.attempts.len() {
                        break;
                    }
                    tracing::warn!(
                        attempt = %attempt.label,
                        model = %attempt.model,
                        error = %error,
                        "provider attempt failed; trying the next one"
                    );
                }
            }
        }

        Err(CoreError::Other(format!(
            "all configured AI routes failed ({})",
            failures.join("; ")
        )))
    }

    fn caps(&self) -> ExecutorCaps {
        self.attempts
            .first()
            .map(|attempt| attempt.executor.caps())
            .unwrap_or(ExecutorCaps {
                structured_output: false,
                streaming: false,
                tools: false,
            })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;

    use super::*;
    use crate::types::Usage;

    struct Fake {
        calls: Arc<AtomicUsize>,
        fail: bool,
    }

    #[async_trait]
    impl Executor for Fake {
        async fn complete(
            &self,
            _request: CompletionRequest,
            deltas: Option<DeltaSender>,
        ) -> Result<CompletionResponse> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err(CoreError::Other("simulated failure".into()));
            }
            if let Some(sender) = deltas {
                let _ = sender.send("ok".into());
            }
            Ok(CompletionResponse {
                text: "ok".into(),
                model: "fake".into(),
                usage: Usage::default(),
            })
        }

        fn caps(&self) -> ExecutorCaps {
            ExecutorCaps {
                structured_output: false,
                streaming: true,
                tools: false,
            }
        }
    }

    fn request() -> CompletionRequest {
        CompletionRequest::new("first", vec![Message::user("hello")])
    }

    #[tokio::test]
    async fn falls_over_to_the_next_attempt() {
        let first = Arc::new(AtomicUsize::new(0));
        let second = Arc::new(AtomicUsize::new(0));
        let executor = FallbackExecutor::new(vec![
            FallbackAttempt::new(
                "primary",
                "primary-model",
                Arc::new(Fake {
                    calls: first.clone(),
                    fail: true,
                }),
            ),
            FallbackAttempt::new(
                "backup",
                "backup-model",
                Arc::new(Fake {
                    calls: second.clone(),
                    fail: false,
                }),
            ),
        ]);

        let response = executor.complete(request(), None).await.expect("backup");
        assert_eq!(response.text, "ok");
        assert_eq!(first.load(Ordering::SeqCst), 1);
        assert_eq!(second.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn reports_every_failed_attempt() {
        let executor = FallbackExecutor::new(vec![FallbackAttempt::new(
            "only",
            "m",
            Arc::new(Fake {
                calls: Arc::new(AtomicUsize::new(0)),
                fail: true,
            }),
        )]);

        let error = executor
            .complete(request(), None)
            .await
            .expect_err("failure");
        assert!(error.to_string().contains("only: simulated failure"));
    }
}
