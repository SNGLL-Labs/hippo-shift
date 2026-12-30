use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub resolved_path: String,
    pub is_git: bool,
    pub laravel_version: Option<String>,
    pub php_constraint: Option<String>,
    pub status: String,
    pub last_scan_at: Option<String>,
    pub project_type: String,
    pub framework: Option<String>,
    pub remote_url: Option<String>,
    pub branch: Option<String>,
    pub last_activity_at: Option<String>,
    pub migration_status: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RequirementRow {
    pub id: String,
    pub tool: String,
    pub required: Option<String>,
    pub installed: Option<String>,
    pub status: String,
    pub platform: String,
    pub install_method: Option<String>,
    pub error: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProviderRow {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub base_url: String,
    pub credential_ref: Option<String>,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProviderModelRow {
    pub id: String,
    pub provider_id: String,
    pub model_id: String,
    pub purpose: String,
    pub context_window: Option<i64>,
    pub input_price: Option<f64>,
    pub output_price: Option<f64>,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AgentRow {
    pub id: String,
    pub kind: String,
    pub executable_path: Option<String>,
    pub version: Option<String>,
    pub acp_supported: bool,
    pub acp_args: Option<String>,
    pub auth_state: Option<String>,
    pub last_probe: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RunRow {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub state: String,
    pub strategy: String,
    pub plan_version_id: Option<String>,
    pub worktree_path: Option<String>,
    pub target_path: Option<String>,
    pub budget_usd: Option<f64>,
    pub spent_usd: f64,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EndpointScanRow {
    pub id: String,
    pub project_id: String,
    pub tree_hash: String,
    pub route_count: i64,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApiEndpointRow {
    pub id: String,
    pub project_id: String,
    pub scan_id: Option<String>,
    pub method: String,
    pub path: String,
    pub handler: Option<String>,
    pub middleware_json: String,
    pub source: String,
    pub line: i64,
    pub confidence: f64,
    pub params_json: String,
    pub body_schema_json: Option<String>,
    pub fingerprint: String,
    pub is_active: i64,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EndpointTestRunRow {
    pub id: String,
    pub endpoint_id: String,
    pub base_url: String,
    pub request_json: String,
    pub response_status: Option<i64>,
    pub duration_ms: Option<i64>,
    pub response_excerpt: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApiAuthProfileRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub credential_ref: String,
    pub header_name: String,
    pub scheme: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseEndpointRow {
    pub id: String,
    pub project_id: String,
    pub role: String,
    pub engine: String,
    pub host: String,
    pub port: i64,
    pub database_name: String,
    pub username: String,
    pub ssl_mode: String,
    pub credential_ref: Option<String>,
    pub last_test_state: Option<String>,
    pub last_test_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseMigrationRow {
    pub id: String,
    pub run_id: String,
    pub project_id: String,
    pub source_endpoint_id: Option<String>,
    pub target_endpoint_id: Option<String>,
    pub source_version: String,
    pub target_version: String,
    pub source_fingerprint: String,
    pub target_fingerprint: Option<String>,
    pub options_json: String,
    pub state: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseObjectRow {
    pub id: String,
    pub run_id: String,
    pub object_type: String,
    pub source_name: String,
    pub target_name: String,
    pub status: String,
    pub risk: String,
    pub payload: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseFindingRow {
    pub id: String,
    pub run_id: String,
    pub finding_id: String,
    pub object_name: Option<String>,
    pub rule_id: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub file: Option<String>,
    pub line: Option<i64>,
    pub proposed_fix: Option<String>,
    pub decision: String,
    pub decision_note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseManualObjectRow {
    pub id: String,
    pub migration_id: String,
    pub object_type: String,
    pub object_name: String,
    pub target_sql: String,
    pub state: String,
    pub validation: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseCutoverRow {
    pub id: String,
    pub migration_id: String,
    pub state: String,
    pub freeze_at: Option<String>,
    pub final_copy_at: Option<String>,
    pub switch_at: Option<String>,
    pub rollback_at: Option<String>,
    pub evidence_json: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseValidationRow {
    pub id: String,
    pub migration_id: String,
    pub object_name: Option<String>,
    pub level: i64,
    pub kind: String,
    pub state: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub detail: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct JobRow {
    pub id: String,
    pub run_id: Option<String>,
    pub kind: String,
    pub payload: String,
    pub state: String,
    pub attempts: i64,
    pub lease_until: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PlanVersionRow {
    pub id: String,
    pub plan_id: String,
    pub version: i64,
    pub payload: String,
    pub approved_at: Option<String>,
    pub approved_by: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PhaseRow {
    pub id: String,
    pub plan_version_id: String,
    pub idx: i64,
    pub name: String,
    pub weight: f64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaskRow {
    pub id: String,
    pub phase_id: String,
    pub kind: String,
    pub title: String,
    pub source_file: Option<String>,
    pub target_files: String,
    pub depends_on: String,
    pub state: String,
    pub complexity: Option<String>,
    pub risk: Option<String>,
    pub attempts: i64,
    pub model_id: Option<String>,
    pub agent_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ConversionRow {
    pub id: String,
    pub run_id: String,
    pub task_id: Option<String>,
    pub source_path: String,
    pub target_path: String,
    pub php: String,
    pub rust: String,
    pub status: String,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ValidationResultRow {
    pub id: String,
    pub validation_run_id: String,
    pub case_name: String,
    pub level: i64,
    pub verdict: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub detail: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ValidationEvidenceRow {
    pub id: String,
    pub project_id: Option<String>,
    pub target_dir: String,
    pub level: i64,
    pub name: String,
    pub state: String,
    pub summary: String,
    pub evidence: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AuditEntryRow {
    pub id: String,
    pub actor: String,
    pub action: String,
    pub target: Option<String>,
    pub scope_hash: Option<String>,
    pub result: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApprovalRow {
    pub id: String,
    pub run_id: Option<String>,
    pub kind: String,
    pub scope_json: String,
    pub scope_hash: String,
    pub state: String,
    pub created_at: String,
    pub decided_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CheckpointRow {
    pub id: String,
    pub run_id: String,
    pub git_commit: Option<String>,
    pub fs_manifest_hash: Option<String>,
    pub label: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct EndpointRow {
    pub id: String,
    pub project_id: String,
    pub method: String,
    pub path: String,
    pub handler: Option<String>,
    pub middleware: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTask {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub source_file: Option<String>,
    pub target_files: Vec<String>,
    pub depends_on: Vec<String>,
    pub complexity: Option<String>,
    pub risk: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewPhase {
    pub name: String,
    pub weight: f64,
    pub tasks: Vec<NewTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProjectLocationRow {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub path: String,
    pub is_default: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UpdateHistoryRow {
    pub id: String,
    pub from_version: String,
    pub to_version: Option<String>,
    pub state: String,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReleaseNoteRow {
    pub version: String,
    pub name: Option<String>,
    pub body: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub html_url: Option<String>,
    pub etag: Option<String>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct GithubAccountRow {
    pub id: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub scopes: Option<String>,
    pub token_ref: String,
    pub connected_at: String,
    pub last_checked: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct GithubRepositoryRow {
    pub id: String,
    pub account_id: String,
    pub github_id: String,
    pub full_name: String,
    pub description: Option<String>,
    pub private: bool,
    pub default_branch: Option<String>,
    pub clone_url: Option<String>,
    pub ssh_url: Option<String>,
    pub permissions: Option<String>,
    pub pushed_at: Option<String>,
    pub cached_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProjectGitStatusRow {
    pub project_id: String,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub dirty: bool,
    pub conflicts: bool,
    pub last_checked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct GitCommitRow {
    pub id: String,
    pub project_id: String,
    pub hash: String,
    pub author: Option<String>,
    pub email: Option<String>,
    pub date: Option<String>,
    pub message: Option<String>,
    pub files_json: String,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct GitBranchRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub is_remote: bool,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub last_commit: Option<String>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PullRequestRow {
    pub id: String,
    pub repo_full_name: String,
    pub number: i64,
    pub title: String,
    pub state: Option<String>,
    pub head_ref: Option<String>,
    pub base_ref: Option<String>,
    pub author: Option<String>,
    pub draft: bool,
    pub payload_json: String,
    pub cached_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SyncHistoryRow {
    pub id: String,
    pub project_id: String,
    pub operation: String,
    pub state: String,
    pub detail: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LocalServiceRow {
    pub id: String,
    pub adapter: String,
    pub name: String,
    pub active_version: Option<String>,
    pub port: i64,
    pub data_path: String,
    pub config_path: Option<String>,
    pub state: String,
    pub autostart: bool,
    pub update_state: Option<String>,
    pub last_checked: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LocalServiceVersionRow {
    pub id: String,
    pub service_id: String,
    pub version: String,
    pub platform: String,
    pub binary_path: String,
    pub archive_url: Option<String>,
    pub sha256: Option<String>,
    pub status: String,
    pub installed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LocalServiceBackupRow {
    pub id: String,
    pub service_id: String,
    pub version: String,
    pub path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LocalProcessRow {
    pub id: String,
    pub service_id: Option<String>,
    pub project_id: Option<String>,
    pub pid: Option<i64>,
    pub state: String,
    pub command_json: String,
    pub log_path: Option<String>,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    pub exit_code: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LocalLogSourceRow {
    pub id: String,
    pub subject_type: String,
    pub subject_id: String,
    pub path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChatConversationRow {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub mode: String,
    pub engine_kind: String,
    pub strategy: String,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub agent_kind: Option<String>,
    pub agent_session_ref: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub archived_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChatMessageRow {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub content_format: String,
    pub status: String,
    pub engine_kind: Option<String>,
    pub model_id: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChatAttachmentRow {
    pub id: String,
    pub conversation_id: String,
    pub message_id: Option<String>,
    pub kind: String,
    pub path: String,
    pub thumb_path: Option<String>,
    pub sha256: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub annotations_json: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChatToolCallRow {
    pub id: String,
    pub message_id: String,
    pub tool_name: String,
    pub arguments_json: String,
    pub status: String,
    pub approval_id: Option<String>,
    pub result_json: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CheckpointFileRow {
    pub checkpoint_id: String,
    pub relative_path: String,
    pub existed: bool,
    pub backup_path: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AiSubagentRow {
    pub id: String,
    pub name: String,
    pub role: String,
    pub provider_id: String,
    pub model_id: String,
    pub system_prompt: Option<String>,
    pub enabled: bool,
    pub position: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AgentPathRow {
    pub agent_kind: String,
    pub path: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DatabaseInstanceRow {
    pub id: String,
    pub engine: String,
    pub version: String,
    pub container_name: String,
    pub port: i64,
    pub database_name: String,
    pub username: String,
    pub data_path: String,
    pub state: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SkillRow {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub version: Option<String>,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub license: Option<String>,
    pub checksum: Option<String>,
    pub path: String,
    pub file_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SkillFileRow {
    pub skill_id: String,
    pub relative_path: String,
    pub sha256: Option<String>,
    pub size: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProjectSkillRow {
    pub project_id: String,
    pub skill_id: String,
    pub enabled: bool,
    pub materialized: bool,
    pub materialized_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDetail {
    pub skill: SkillRow,
    pub files: Vec<SkillFileRow>,
    pub instructions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub projects: i64,
    pub runs_running: i64,
    pub runs_paused: i64,
    pub runs_completed: i64,
    pub runs_failed: i64,
    pub last_analysis_at: Option<String>,
    pub last_activity_at: Option<String>,
    pub healthy_agents: i64,
    pub configured_providers: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub estimated_cost_usd: f64,
}
