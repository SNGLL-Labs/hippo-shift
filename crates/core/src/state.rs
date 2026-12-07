use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// Lifecycle of a migration task. Only the transitions encoded here are legal;
/// storage and the conversion engine both enforce them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    #[default]
    Pending,
    Analyzing,
    InProgress,
    Generated,
    Compiling,
    Testing,
    Passed,
    Failed,
    NeedsReview,
    Approved,
    Skipped,
}

impl TaskState {
    pub const ALL: [TaskState; 11] = [
        TaskState::Pending,
        TaskState::Analyzing,
        TaskState::InProgress,
        TaskState::Generated,
        TaskState::Compiling,
        TaskState::Testing,
        TaskState::Passed,
        TaskState::Failed,
        TaskState::NeedsReview,
        TaskState::Approved,
        TaskState::Skipped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TaskState::Pending => "pending",
            TaskState::Analyzing => "analyzing",
            TaskState::InProgress => "in_progress",
            TaskState::Generated => "generated",
            TaskState::Compiling => "compiling",
            TaskState::Testing => "testing",
            TaskState::Passed => "passed",
            TaskState::Failed => "failed",
            TaskState::NeedsReview => "needs_review",
            TaskState::Approved => "approved",
            TaskState::Skipped => "skipped",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            TaskState::Passed | TaskState::Failed | TaskState::Approved | TaskState::Skipped
        )
    }

    pub fn is_success(self) -> bool {
        matches!(self, TaskState::Passed | TaskState::Approved)
    }

    pub fn can_transition_to(self, next: TaskState) -> bool {
        use TaskState::*;
        matches!(
            (self, next),
            (Pending, Analyzing)
                | (Pending, Skipped)
                | (Analyzing, InProgress)
                | (Analyzing, NeedsReview)
                | (Analyzing, Failed)
                | (InProgress, Generated)
                | (InProgress, NeedsReview)
                | (InProgress, Failed)
                | (Generated, Compiling)
                | (Generated, NeedsReview)
                | (Generated, Failed)
                | (Compiling, Testing)
                | (Compiling, Failed)
                | (Testing, Passed)
                | (Testing, Failed)
                | (Testing, NeedsReview)
                | (NeedsReview, InProgress)
                | (NeedsReview, Approved)
                | (NeedsReview, Skipped)
                | (NeedsReview, Failed)
                | (Failed, InProgress)
                | (Failed, Skipped)
                | (Passed, Approved)
        )
    }

    pub fn transition(self, next: TaskState) -> Result<TaskState, CoreError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(CoreError::InvalidTransition {
                from: self.as_str().to_string(),
                to: next.as_str().to_string(),
            })
        }
    }
}

impl fmt::Display for TaskState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TaskState {
    type Err = CoreError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        TaskState::ALL
            .into_iter()
            .find(|state| state.as_str() == value)
            .ok_or_else(|| CoreError::Invalid(format!("unknown task state: {value}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_is_allowed() {
        let mut state = TaskState::Pending;
        for next in [
            TaskState::Analyzing,
            TaskState::InProgress,
            TaskState::Generated,
            TaskState::Compiling,
            TaskState::Testing,
            TaskState::Passed,
            TaskState::Approved,
        ] {
            state = state
                .transition(next)
                .expect("transition should be allowed");
        }
        assert!(state.is_terminal());
        assert!(state.is_success());
    }

    #[test]
    fn cannot_skip_compilation_or_testing() {
        let err = TaskState::Generated
            .transition(TaskState::Passed)
            .expect_err("generated cannot jump to passed");
        assert!(matches!(err, CoreError::InvalidTransition { .. }));
    }

    #[test]
    fn round_trips_through_text() {
        for state in TaskState::ALL {
            assert_eq!(state.as_str().parse::<TaskState>().unwrap(), state);
        }
    }
}
