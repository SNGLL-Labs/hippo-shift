use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Analysis,
    Upgrade,
    Migration,
    Validation,
}

impl RunKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RunKind::Analysis => "analysis",
            RunKind::Upgrade => "upgrade",
            RunKind::Migration => "migration",
            RunKind::Validation => "validation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Queued,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl RunState {
    pub fn as_str(self) -> &'static str {
        match self {
            RunState::Queued => "queued",
            RunState::Running => "running",
            RunState::Paused => "paused",
            RunState::Completed => "completed",
            RunState::Failed => "failed",
            RunState::Cancelled => "cancelled",
            RunState::Interrupted => "interrupted",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            RunState::Completed | RunState::Failed | RunState::Cancelled
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequirementStatus {
    Installed,
    Missing,
    Incompatible,
    Outdated,
    Error,
    Incomplete,
}

impl RequirementStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RequirementStatus::Installed => "installed",
            RequirementStatus::Missing => "missing",
            RequirementStatus::Incompatible => "incompatible",
            RequirementStatus::Outdated => "outdated",
            RequirementStatus::Error => "error",
            RequirementStatus::Incomplete => "incomplete",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Complexity {
    Low,
    Medium,
    High,
}

impl Complexity {
    pub fn as_str(self) -> &'static str {
        match self {
            Complexity::Low => "low",
            Complexity::Medium => "medium",
            Complexity::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Unknown,
}

impl RiskLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
            RiskLevel::Unknown => "unknown",
        }
    }
}

/// The task family a model is configured for. Providers can pick different
/// models per purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelPurpose {
    Analysis,
    Planning,
    Conversion,
    Repair,
    SecurityReview,
    Documentation,
    Git,
    Chat,
}

impl ModelPurpose {
    pub const ALL: [ModelPurpose; 8] = [
        ModelPurpose::Analysis,
        ModelPurpose::Planning,
        ModelPurpose::Conversion,
        ModelPurpose::Repair,
        ModelPurpose::SecurityReview,
        ModelPurpose::Documentation,
        ModelPurpose::Git,
        ModelPurpose::Chat,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ModelPurpose::Analysis => "analysis",
            ModelPurpose::Planning => "planning",
            ModelPurpose::Conversion => "conversion",
            ModelPurpose::Repair => "repair",
            ModelPurpose::SecurityReview => "security_review",
            ModelPurpose::Documentation => "documentation",
            ModelPurpose::Git => "git",
            ModelPurpose::Chat => "chat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationVerdict {
    Equivalent,
    AcceptedDifference,
    Mismatch,
    Failed,
    Unvalidated,
}

impl ValidationVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            ValidationVerdict::Equivalent => "equivalent",
            ValidationVerdict::AcceptedDifference => "accepted_difference",
            ValidationVerdict::Mismatch => "mismatch",
            ValidationVerdict::Failed => "failed",
            ValidationVerdict::Unvalidated => "unvalidated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    Pending,
    Approved,
    Rejected,
    Expired,
}

impl ApprovalState {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalState::Pending => "pending",
            ApprovalState::Approved => "approved",
            ApprovalState::Rejected => "rejected",
            ApprovalState::Expired => "expired",
        }
    }
}
