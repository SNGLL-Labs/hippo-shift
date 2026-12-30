import { invoke } from "@tauri-apps/api/core";

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "string") {
      throw new Error(error, { cause: error });
    }
    if (error instanceof Error) {
      throw error;
    }
    throw new Error(JSON.stringify(error), { cause: error });
  }
}

export type HealthInfo = {
  version: string;
  db_path: string;
  data_dir: string;
  database_ok: boolean;
};

export type DashboardSummary = {
  projects: number;
  runs_running: number;
  runs_paused: number;
  runs_completed: number;
  runs_failed: number;
  last_analysis_at: string | null;
  last_activity_at: string | null;
  healthy_agents: number;
  configured_providers: number;
  tokens_in: number;
  tokens_out: number;
  estimated_cost_usd: number;
};

export type Project = {
  id: string;
  name: string;
  root_path: string;
  resolved_path: string;
  is_git: boolean;
  laravel_version: string | null;
  php_constraint: string | null;
  status: string;
  last_scan_at: string | null;
  project_type: string;
  framework: string | null;
  remote_url: string | null;
  branch: string | null;
  last_activity_at: string | null;
  migration_status: string | null;
  created_at: string;
  updated_at: string;
};

export type Run = {
  id: string;
  project_id: string;
  kind: string;
  state: string;
  strategy: string;
  plan_version_id: string | null;
  worktree_path: string | null;
  target_path: string | null;
  budget_usd: number | null;
  spent_usd: number;
  error: string | null;
  created_at: string;
  updated_at: string;
};

export type Endpoint = {
  id: string;
  project_id: string;
  method: string;
  path: string;
  handler: string | null;
  middleware: string | null;
  source: string | null;
};

export type RouteInfo = {
  method: string;
  path: string;
  handler: string | null;
  middleware: string[];
  source: string;
  line: number;
  confidence: number;
};

export type RelationInfo = { method: string; kind: string; target: string };

export type ModelInfo = {
  class: string;
  file: string;
  table: string | null;
  fillable: string[];
  casts: Record<string, string>;
  relations: RelationInfo[];
  line: number;
};

export type FormRequestInfo = {
  class: string;
  file: string;
  rules: Record<string, string>;
  line: number;
};

export type ColumnInfo = {
  name: string;
  kind: string;
  nullable: boolean;
  default: string | null;
};

export type MigrationInfo = {
  table: string;
  file: string;
  columns: ColumnInfo[];
  line: number;
};

export type DependencyGraph = {
  nodes: { id: string; kind: string; file: string | null }[];
  edges: { from: string; to: string }[];
  cycles: string[][];
};

export type Risk = {
  id: string;
  level: string;
  title: string;
  detail: string;
  files: string[];
};

export type Analysis = {
  scan: {
    name: string;
    root: string;
    laravel_version: string | null;
    laravel_constraint: string | null;
    php_constraint: string | null;
    is_git: boolean;
    file_count: number;
    total_bytes: number;
    tree_hash: string;
    categories: { category: string; count: number; files: string[] }[];
    excluded: string[];
    warnings: string[];
  };
  composer: {
    name: string;
    laravel_constraint: string | null;
    laravel_version: string | null;
    php_constraint: string | null;
    require: Record<string, string>;
    require_dev: Record<string, string>;
    scripts: string[];
    psr4: Record<string, string>;
    lock_package_count: number;
  };
  routes: RouteInfo[];
  models: ModelInfo[];
  requests: FormRequestInfo[];
  migrations: MigrationInfo[];
  graph: DependencyGraph;
  risks: Risk[];
  unsupported: string[];
  generated_at: string;
};

export type ProjectDetail = {
  project: Project;
  runs: Run[];
  endpoints: Endpoint[];
  analysis: Analysis | null;
};

export type AnalysisSummary = {
  run_id: string;
  project_id: string;
  analysis: Analysis;
};

export type RequirementRow = {
  id: string;
  tool: string;
  required: string | null;
  installed: string | null;
  status: string;
  platform: string;
  install_method: string | null;
  error: string | null;
  checked_at: string;
};

export type ToolReport = {
  tool: string;
  required: boolean;
  required_version: string | null;
  installed_version: string | null;
  status: string;
  platform: string;
  executable: string | null;
  install_method: string | null;
  install_command: string[] | null;
  requires_privileges: boolean;
  instructions: string;
  note: string;
  error: string | null;
};

export type InstallPlan = {
  tool: string;
  method: string;
  program: string | null;
  argv: string[];
  requires_privileges: boolean;
  instructions: string;
};

export type Provider = {
  id: string;
  kind: string;
  label: string;
  base_url: string;
  credential_ref: string | null;
  enabled: boolean;
  created_at: string;
  updated_at: string;
};

export type ProviderModel = {
  id: string;
  provider_id: string;
  model_id: string;
  purpose: string;
  context_window: number | null;
  input_price: number | null;
  output_price: number | null;
  available: boolean;
};

export type Agent = {
  id: string;
  kind: string;
  executable_path: string | null;
  version: string | null;
  acp_supported: boolean;
  acp_args: string | null;
  auth_state: string | null;
  last_probe: string | null;
};

export type AiSubagent = {
  id: string;
  name: string;
  role: string;
  provider_id: string;
  model_id: string;
  system_prompt: string | null;
  enabled: boolean;
  position: number;
  created_at: string;
  updated_at: string;
};

export type SubagentsState = {
  enabled: boolean;
  agents: AiSubagent[];
};

export type PlanVersion = {
  id: string;
  plan_id: string;
  version: number;
  payload: string;
  approved_at: string | null;
  approved_by: string | null;
  created_at: string;
};

export type Phase = {
  id: string;
  plan_version_id: string;
  idx: number;
  name: string;
  weight: number;
  state: string;
};

export type PlanTask = {
  id: string;
  phase_id: string;
  kind: string;
  title: string;
  source_file: string | null;
  target_files: string;
  depends_on: string;
  state: string;
  complexity: string | null;
  risk: string | null;
  attempts: number;
  model_id: string | null;
  agent_id: string | null;
  created_at: string;
  updated_at: string;
};

export type PlanView = {
  run: Run;
  version: PlanVersion;
  phases: Phase[];
  tasks: PlanTask[];
};

export type ApiEndpoint = {
  id: string;
  project_id: string;
  scan_id: string | null;
  method: string;
  path: string;
  handler: string | null;
  middleware_json: string;
  source: string;
  line: number;
  confidence: number;
  params_json: string;
  body_schema_json: string | null;
  fingerprint: string;
  is_active: number;
  first_seen_at: string;
  last_seen_at: string;
  created_at: string;
  updated_at: string;
};

export type EndpointScanView = {
  scan: {
    id: string;
    project_id: string;
    tree_hash: string;
    route_count: number;
    status: string;
    created_at: string;
  };
  endpoints: ApiEndpoint[];
  unchanged: boolean;
};

export type EndpointTestRun = {
  id: string;
  endpoint_id: string;
  base_url: string;
  request_json: string;
  response_status: number | null;
  duration_ms: number | null;
  response_excerpt: string | null;
  error: string | null;
  created_at: string;
};

export type ApiAuthProfile = {
  id: string;
  project_id: string;
  name: string;
  credential_ref: string;
  header_name: string;
  scheme: string;
  created_at: string;
  updated_at: string;
};

export type EndpointBatchResult = {
  endpoint_id: string;
  path: string;
  status: number | null;
  duration_ms: number;
  error: string | null;
};

export type EndpointTestResult = {
  run: EndpointTestRun;
  status: number | null;
  duration_ms: number;
  body_excerpt: string;
  truncated: boolean;
};

export type DatabaseEndpoint = {
  id: string;
  project_id: string;
  role: "source" | "target";
  engine: "mysql" | "postgres";
  host: string;
  port: number;
  database_name: string;
  username: string;
  ssl_mode: string;
  credential_ref: string | null;
  last_test_state: string | null;
  last_test_at: string | null;
  created_at: string;
  updated_at: string;
};

export type DatabaseColumn = {
  name: string;
  source_type: string;
  target_type: string;
  nullable: boolean;
  default: string | null;
  notes: string[];
};

export type DatabaseObject = {
  id: string;
  object_type: string;
  name: string;
  target_name: string;
  source_file: string | null;
  line: number | null;
  status: string;
  risk: string;
  columns: DatabaseColumn[];
  notes: string[];
};

export type DatabaseFinding = {
  id: string;
  finding_id: string;
  run_id?: string;
  object_name: string | null;
  rule_id: string;
  severity: string;
  title: string;
  detail: string;
  file: string | null;
  line: number | null;
  proposed_fix: string | null;
  decision: string;
  decision_note: string | null;
  created_at?: string;
  updated_at?: string;
};

export type DatabaseAnalysis = {
  generated_at: string;
  project_name: string;
  source_version: string;
  target_version: string;
  source_fingerprint: string;
  target_profile: string;
  objects: DatabaseObject[];
  findings: DatabaseFinding[];
  required_extensions: string[];
  required_packages: {
    package: string;
    current: string | null;
    proposed: string | null;
    reason: string;
    severity: string;
  }[];
  summary: {
    tables: number;
    columns: number;
    blockers: number;
    high: number;
    medium: number;
    low: number;
    ready_objects: number;
    review_objects: number;
    blocked_objects: number;
  };
};

export type DatabaseAnalysisView = {
  run: Run;
  analysis: DatabaseAnalysis;
};

export type DatabaseMigration = {
  id: string;
  run_id: string;
  project_id: string;
  source_endpoint_id: string | null;
  target_endpoint_id: string | null;
  source_version: string;
  target_version: string;
  source_fingerprint: string;
  target_fingerprint: string | null;
  options_json: string;
  state: string;
  created_at: string;
  updated_at: string;
};

export type DatabasePlanView = {
  run: Run;
  version: PlanVersion;
  phases: Phase[];
  tasks: PlanTask[];
  migration: DatabaseMigration | null;
  blockers: number;
};

export type DatabaseConnectionTest = {
  state: string;
  version: string | null;
  target_profile: string | null;
  extensions: string[];
  can_create: boolean;
  detail: string;
};

export type DatabaseProfile = {
  version: string;
  server_version_num_min: number;
  server_version_num_max: number;
  verified: boolean;
  synthetic: boolean;
  preview: boolean;
  extensions: string[];
  features: string[];
  notes: string[];
};

export type DatabaseArtifacts = {
  run_id: string;
  migration_id: string | null;
  schema_sql: string;
  baseline_migration: string;
  report_markdown: string;
  files: string[];
  code_changes: number;
  blockers: number;
};

export type DatabaseValidation = {
  id: string;
  migration_id: string;
  object_name: string | null;
  level: number;
  kind: string;
  state: string;
  expected: string | null;
  actual: string | null;
  detail: string | null;
  created_at: string;
};

export type DatabaseWorktree = {
  worktree: string;
  branch: string;
  files: string[];
};

export type DatabaseDataCopyReport = {
  tables: number;
  rows: number;
  state: string;
  detail: string;
};

export type DatabaseDataHashReport = {
  tables: number;
  state: string;
  detail: string;
};

export type DatabaseManualObject = {
  id: string;
  migration_id: string;
  object_type: string;
  object_name: string;
  target_sql: string;
  state: string;
  validation: string | null;
  created_at: string;
  updated_at: string;
};

export type DatabaseSchemaReport = {
  tables: number;
  columns: number;
  passed: boolean;
  detail: string;
};

export type DatabaseCutover = {
  state: string;
  checks: string[];
  runbook: string;
  file: string;
};

export type UpgradeChange = { package: string; from: string | null; to: string };
export type UpgradeStep = {
  from: string;
  to: string;
  guide: string;
  notes: string[];
  changes: UpgradeChange[];
};
export type UpgradePlan = {
  current: string | null;
  target: string;
  steps: UpgradeStep[];
  blocked: string[];
};
export type UpgradeView = {
  plan: UpgradePlan;
  worktree: string | null;
  run_id: string | null;
};

export type GeneratedFile = { path: string; contents: string };
export type ConversionDraft = {
  source_path: string;
  target_files: GeneratedFile[];
  notes: string[];
  reasons: string[];
  status: string;
};
export type Checkpoint = {
  id: string;
  run_id: string;
  git_commit: string | null;
  fs_manifest_hash: string | null;
  label: string;
  created_at: string;
};
export type ConversionResult = {
  checkpoint_id?: string | null;
  checkpoint_ids?: string[];
  run_id: string;
  target_dir: string;
  written: string[];
  drafts: ConversionDraft[];
  review?: string | null;
};
export type ConversionRow = {
  id: string;
  run_id: string;
  task_id: string | null;
  source_path: string;
  target_path: string;
  php: string;
  rust: string;
  status: string;
  notes: string | null;
  created_at: string;
  updated_at: string;
};

export type CompileReport = {
  success: boolean;
  command: string;
  output: string;
  duration_ms: number;
};

export type Comparison = {
  verdict: string;
  differences: { path: string; expected: string; actual: string; accepted: boolean }[];
};

export type SecurityFinding = {
  severity: string;
  rule: string;
  file: string;
  line: number;
  excerpt: string;
};

export type SecurityReport = {
  passed: boolean;
  scanned_files: number;
  high: number;
  medium: number;
  findings: SecurityFinding[];
  summary: string;
};

export type PowerStatus = {
  prevent_sleep: boolean;
  shutdown_when_done: boolean;
  running: number;
  inhibiting: boolean;
  shutdown_pending: boolean;
  platform: string;
};
export type PluginManifest = {
  id: string;
  name: string;
  version: string;
  description: string;
  kind: string;
  entry: string | null;
  capabilities: string[];
  permissions: string[];
};

export type PluginEntry = {
  manifest: PluginManifest;
  path: string;
  valid: boolean;
  errors: string[];
};

export type PluginReport = { plugins: PluginEntry[]; errors: string[]; summary: string };
export type FlutterCall = {
  service: string | null;
  method: string;
  path: string;
  raw_path: string;
  base_url: string | null;
  client: string;
  file: string;
  line: number;
  auth: boolean;
  refresh: boolean;
  payload_fields: string[];
};

export type FlutterEndpoint = {
  method: string;
  path: string;
  handler: string | null;
  source: string | null;
};

export type FlutterMapping = {
  call: FlutterCall;
  laravel: FlutterEndpoint | null;
  rust: FlutterEndpoint | null;
  status: string;
};

export type FlutterRefreshFlow = { file: string; line: number; marker: string };

export type FlutterReport = {
  calls: FlutterCall[];
  mappings: FlutterMapping[];
  services: string[];
  base_urls: string[];
  refresh_flows: FlutterRefreshFlow[];
  files_scanned: number;
  mapped: number;
  rust_present: number;
  rust_checked: boolean;
  unmapped: number;
  contract_test: string;
  summary: string;
};
export type ContractRoute = { method: string; path: string };

export type ApiCompatibilityReport = {
  passed: boolean;
  expected: ContractRoute[];
  generated: ContractRoute[];
  missing: ContractRoute[];
  unexpected: ContractRoute[];
  summary: string;
};

export type ReplayCase = {
  name: string;
  method: string;
  path: string;
  php_status: number;
  rust_status: number;
  comparison: Comparison;
};

export type ReplayReport = {
  passed: boolean;
  total: number;
  passed_cases: number;
  cases: ReplayCase[];
  summary: string;
};

export type EvidenceEntry = {
  level: number;
  name: string;
  state: string;
  summary: string;
  evidence: unknown;
  created_at: string | null;
};

export type GateReport = {
  ready: boolean;
  latest: EvidenceEntry[];
  missing: number[];
  failed: number[];
  summary: string;
};
export type Approval = {
  id: string;
  run_id: string | null;
  kind: string;
  scope_json: string;
  scope_hash: string;
  state: string;
  created_at: string;
  decided_at: string | null;
};

export type AuditEntry = {
  id: string;
  actor: string;
  action: string;
  target: string | null;
  scope_hash: string | null;
  result: string;
  created_at: string;
};

export type ReportResult = { path: string; content: string };

export type ProjectLocation = {
  id: string;
  project_id: string;
  kind: string;
  path: string;
  is_default: boolean;
  created_at: string;
};

export type GitFileStatus = {
  path: string;
  original_path: string | null;
  index_status: string;
  worktree_status: string;
  kind: string;
  staged: boolean;
  conflict: boolean;
};

export type GitStatus = {
  repo_root: string | null;
  branch: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  files: GitFileStatus[];
  clean: boolean;
  conflicts: boolean;
};

export type GitCommit = {
  hash: string;
  author: string;
  email: string;
  date: string;
  message: string;
  files: string[];
};

export type GitBranch = {
  name: string;
  is_remote: boolean;
  is_current: boolean;
  upstream: string | null;
  last_commit: string | null;
};

export type GitRemote = { name: string; url: string };

export type GithubAccount = {
  id: string;
  login: string;
  avatar_url: string | null;
  scopes: string | null;
  token_ref: string;
  connected_at: string;
  last_checked: string | null;
};

export type GithubRepository = {
  id: string;
  account_id: string;
  github_id: string;
  full_name: string;
  description: string | null;
  private: boolean;
  default_branch: string | null;
  clone_url: string | null;
  ssh_url: string | null;
  permissions: string | null;
  pushed_at: string | null;
  cached_at: string;
};

export type GithubConnectView = {
  device_code: string;
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
  scopes: string;
};

export type GithubPollView = {
  status: "pending" | "slow_down" | "connected" | "failed";
  account: GithubAccount | null;
  message: string | null;
};

export type GithubPullUser = { login: string; avatar_url: string | null };
export type GithubPullRef = { ref: string; sha: string | null };
export type GithubPullRequest = {
  number: number;
  title: string;
  body: string | null;
  state: string;
  draft: boolean;
  html_url: string | null;
  user: GithubPullUser;
  head: GithubPullRef;
  base: GithubPullRef;
  created_at: string | null;
  updated_at: string | null;
  merged: boolean | null;
};
export type GithubPullReview = {
  id: number;
  state: string;
  body: string | null;
  submitted_at: string | null;
  user: GithubPullUser;
};
export type GithubPullComment = {
  id: number;
  body: string | null;
  path: string | null;
  line: number | null;
  created_at: string | null;
  user: GithubPullUser;
};

export type ReleaseNote = {
  version: string;
  name: string | null;
  body: string;
  published_at: string | null;
  prerelease: boolean;
  html_url: string | null;
  etag: string | null;
  fetched_at: string;
};

export type UpdateCheck = {
  state: string;
  installed: string;
  latest: string | null;
  available: boolean;
  reason: string;
  release: ReleaseNote | null;
  last_check_at: string | null;
  should_notify: boolean;
  message: string | null;
};

export type UpdateHistory = {
  id: string;
  from_version: string;
  to_version: string | null;
  state: string;
  error: string | null;
  started_at: string;
  finished_at: string | null;
};

export type ChatConversation = {
  id: string;
  project_id: string | null;
  title: string;
  mode: string;
  engine_kind: string;
  strategy: string;
  provider_id: string | null;
  model_id: string | null;
  agent_kind: string | null;
  agent_session_ref: string | null;
  created_at: string;
  updated_at: string;
  archived_at: string | null;
};
export type ChatMessage = {
  id: string;
  conversation_id: string;
  role: string;
  content: string;
  content_format: string;
  status: string;
  engine_kind: string | null;
  model_id: string | null;
  error: string | null;
  created_at: string;
};
export type ChatAttachment = {
  id: string;
  conversation_id: string;
  message_id: string | null;
  kind: string;
  path: string;
  thumb_path: string | null;
  sha256: string | null;
  width: number | null;
  height: number | null;
  annotations_json: string | null;
  created_at: string;
};
export type ChatConversationDetail = {
  conversation: ChatConversation;
  messages: ChatMessage[];
  attachments: ChatAttachment[];
};

export type Skill = {
  id: string;
  slug: string;
  name: string;
  description: string;
  version: string | null;
  source_kind: string;
  source_ref: string | null;
  license: string | null;
  checksum: string | null;
  path: string;
  file_count: number;
  created_at: string;
  updated_at: string;
};

export type SkillFile = {
  skill_id: string;
  relative_path: string;
  sha256: string | null;
  size: number;
};

export type SkillDetail = {
  skill: Skill;
  files: SkillFile[];
  instructions: string;
};

export type ProjectSkill = {
  project_id: string;
  skill_id: string;
  enabled: boolean;
  materialized: boolean;
  materialized_path: string | null;
  created_at: string;
};

export type SkillMaterializeResult = {
  path: string;
  backup: string | null;
};

export type McpStatus = {
  enabled: boolean;
  port: number | null;
  endpoint: string | null;
  command: string;
  args: string[];
  message: string | null;
  claude: string | null;
  codex: string | null;
  opencode: string | null;
};

export type MonitorInfo = {
  id: number;
  name: string;
  width: number;
  height: number;
  primary: boolean;
};

export type WindowInfo = {
  id: number;
  title: string;
  app_name: string;
  width: number;
  height: number;
};

export type ScreenshotCapture = {
  data_url: string;
  width: number;
  height: number;
  source_width: number;
  source_height: number;
};

export type LocalAdapter = { id: string; label: string };
export type LocalServiceVersion = {
  id: string;
  service_id: string;
  version: string;
  platform: string;
  binary_path: string;
  archive_url: string | null;
  sha256: string | null;
  status: string;
  installed_at: string;
};
export type LocalProcessStatus = {
  key: string;
  state: string;
  pid: number | null;
  started_at: string | null;
  stopped_at: string | null;
  exit_code: number | null;
  restarts: number;
  error: string | null;
};
export type LocalService = {
  id: string;
  adapter: string;
  name: string;
  active_version: string | null;
  port: number;
  data_path: string;
  config_path: string | null;
  state: string;
  autostart: boolean;
  update_state: string | null;
  latest_version: string | null;
  last_checked: string | null;
  created_at: string;
  updated_at: string;
};
export type DatabaseEngineInfo = {
  id: string;
  label: string;
  default_version: string;
  internal_port: number;
};

export type DatabaseBackupInfo = {
  path: string;
  name: string;
  size: number;
  created_at: string;
};
export type DatabaseInstance = {
  id: string;
  engine: string;
  version: string;
  container_name: string;
  port: number;
  database_name: string;
  username: string;
  data_path: string;
  state: string;
  created_at: string;
  updated_at: string;
};
export type LocalServiceView = {
  service: LocalService;
  status: LocalProcessStatus | null;
  versions: LocalServiceVersion[];
};
export type LocalCatalogVersion = {
  version: string;
  tag: string;
  name: string | null;
  published_at: string | null;
  prerelease: boolean;
  asset_name: string | null;
  asset_url: string | null;
  asset_size: number | null;
  checksums_name: string | null;
  checksums_url: string | null;
};
export type LocalLogLine = { line: string; stderr: boolean; at: string };
export type LocalUpdateCheck = {
  active: string | null;
  latest: string | null;
  available: boolean;
};

export type UpdatesSettings = {
  installed: string;
  auto_check: boolean;
  auto_download: boolean;
  stable_only: boolean;
  allow_prerelease: boolean;
  notify: boolean;
  last_check_at: string | null;
  last_notified_version: string | null;
};

export const api = {
  health: () => call<HealthInfo>("health_check"),
  dashboard: () => call<DashboardSummary>("dashboard_summary"),
  settingsGet: (key: string) => call<string | null>("settings_get", { key }),
  settingsSet: (key: string, value: string) => call<void>("settings_set", { key, value }),
  auditList: (limit = 100) => call<AuditEntry[]>("audit_list", { limit }),
  runsList: (projectId?: string, limit = 100) =>
    call<Run[]>("runs_list", { projectId: projectId ?? null, limit }),

  projects: () => call<Project[]>("projects_list"),
  projectAdd: (rootPath: string, name?: string) =>
    call<Project>("project_add", { rootPath, name: name ?? null }),
  projectOpen: (projectId: string) => call<ProjectDetail>("project_open", { projectId }),
  projectDelete: (projectId: string) => call<void>("project_delete", { projectId }),
  projectUpdate: (input: {
    projectId: string;
    name: string;
    rootPath: string;
    resolvedPath: string;
    projectType: string;
    framework?: string | null;
    remoteUrl?: string | null;
    branch?: string | null;
    migrationStatus?: string | null;
  }) => call<Project>("project_update", input),
  projectRefresh: (projectId: string) =>
    call<Project>("project_refresh_metadata", { projectId }),
  projectDeleteFiles: (projectId: string, confirmation: string, approvalId: string) =>
    call<void>("project_delete_files", { projectId, confirmation, approvalId }),
  projectLocations: (projectId: string) =>
    call<ProjectLocation[]>("project_locations_list", { projectId }),
  projectLocationSet: (
    projectId: string,
    kind: string,
    path: string,
    isDefault: boolean,
  ) =>
    call<ProjectLocation>("project_location_set", {
      projectId,
      kind,
      path,
      isDefault,
    }),
  projectLocationRemove: (projectId: string, locationId: string) =>
    call<void>("project_location_remove", { projectId, locationId }),
  pickDirectory: () => call<string | null>("pick_directory"),

  gitStatus: (projectId: string) => call<GitStatus>("git_status", { projectId }),
  gitDiff: (projectId: string, path?: string | null, staged = false) =>
    call<string>("git_diff", { projectId, path: path ?? null, staged }),
  gitStage: (projectId: string, paths: string[]) =>
    call<void>("git_stage", { projectId, paths }),
  gitUnstage: (projectId: string, paths: string[]) =>
    call<void>("git_unstage", { projectId, paths }),
  gitDiscard: (
    projectId: string,
    paths: string[],
    includeUntracked: boolean,
    approvalId: string,
  ) =>
    call<void>("git_discard", {
      projectId,
      paths,
      includeUntracked,
      approvalId,
    }),
  gitCommit: (projectId: string, message: string) =>
    call<string | null>("git_commit", { projectId, message }),
  gitLog: (projectId: string, limit = 30) =>
    call<GitCommit[]>("git_log", { projectId, limit }),
  gitBranches: (projectId: string) =>
    call<GitBranch[]>("git_branches", { projectId }),
  gitSwitch: (projectId: string, branch: string, stash = false) =>
    call<void>("git_switch", { projectId, branch, stash }),
  gitCreateBranch: (projectId: string, branch: string) =>
    call<void>("git_create_branch", { projectId, branch }),
  gitRenameBranch: (projectId: string, from: string, to: string) =>
    call<void>("git_rename_branch", { projectId, from, to }),
  gitDeleteBranch: (
    projectId: string,
    branch: string,
    force: boolean,
    approvalId: string,
  ) =>
    call<void>("git_delete_branch", { projectId, branch, force, approvalId }),
  gitPublishBranch: (
    projectId: string,
    branch: string,
    remote: string,
    approvalId: string,
  ) =>
    call<void>("git_publish_branch", { projectId, branch, remote, approvalId }),
  gitFetch: (projectId: string) => call<string>("git_fetch", { projectId }),
  gitPull: (
    projectId: string,
    remote: string | null,
    branch: string | null,
    approvalId: string,
  ) => call<string>("git_pull", { projectId, remote, branch, approvalId }),
  gitPush: (
    projectId: string,
    remote: string | null,
    branch: string | null,
    approvalId: string,
  ) => call<string>("git_push", { projectId, remote, branch, approvalId }),
  gitMerge: (projectId: string, branch: string, noFf: boolean, approvalId: string) =>
    call<string>("git_merge", { projectId, branch, noFf, approvalId }),
  gitSyncStatus: (projectId: string) => call<GitStatus>("git_sync_status", { projectId }),
  gitRemotes: (projectId: string) => call<GitRemote[]>("git_remotes", { projectId }),
  gitStash: (projectId: string, message: string) =>
    call<void>("git_stash", { projectId, message }),
  gitStashPop: (projectId: string) => call<void>("git_stash_pop", { projectId }),

  githubConnectStart: () => call<GithubConnectView>("github_connect_start"),
  githubConnectPoll: (deviceCode: string) =>
    call<GithubPollView>("github_connect_poll", { deviceCode }),
  githubDisconnect: () => call<void>("github_disconnect"),
  githubAccount: () => call<GithubAccount | null>("github_account"),
  githubTest: () => call<string>("github_test_connection"),
  githubRepositoriesSync: () => call<GithubRepository[]>("github_repositories_sync"),
  githubRepositories: () => call<GithubRepository[]>("github_repositories_list"),
  githubClone: (fullName: string, destination: string, branch?: string | null) =>
    call<Project>("github_clone", { fullName, destination, branch: branch ?? null }),
  githubReleases: (perPage = 20) =>
    call<ReleaseNote[]>("github_releases", { perPage }),
  githubReleasesCached: (limit = 50) =>
    call<ReleaseNote[]>("github_releases_cached", { limit }),
  githubPullRequests: (repoFullName: string, sync = false) =>
    call<GithubPullRequest[]>("github_pull_requests", { repoFullName, sync }),
  githubPullReviews: (repoFullName: string, number: number) =>
    call<GithubPullReview[]>("github_pull_reviews", { repoFullName, number }),
  githubPullComments: (repoFullName: string, number: number) =>
    call<GithubPullComment[]>("github_pull_comments", { repoFullName, number }),
  githubCreatePullRequest: (input: {
    repoFullName: string;
    title: string;
    head: string;
    base: string;
    body: string;
    draft: boolean;
    approvalId: string;
  }) => call<GithubPullRequest>("github_create_pull_request", input),

  updatesCheck: () => call<UpdateCheck>("updates_check"),
  updatesMarkNotified: (version: string) =>
    call<void>("updates_mark_notified", { version }),
  updatesHistory: (limit = 30) =>
    call<UpdateHistory[]>("updates_history", { limit }),
  updatesSettings: () => call<UpdatesSettings>("updates_settings"),
  updatesDownloadInstall: (approvalId: string) =>
    call<void>("updates_download_install", { approvalId }),
  updatesRelaunch: () => call<void>("updates_relaunch"),

  chatConversations: (projectId?: string | null) =>
    call<ChatConversation[]>("chat_conversations", { projectId: projectId ?? null }),
  chatConversationCreate: (input: {
    projectId?: string | null;
    title?: string;
    mode?: string;
    engineKind?: string;
    strategy?: string;
    agentKind?: string | null;
  }) =>
    call<ChatConversation>("chat_conversation_create", {
      projectId: input.projectId ?? null,
      title: input.title ?? null,
      mode: input.mode ?? null,
      engineKind: input.engineKind ?? null,
      strategy: input.strategy ?? null,
      agentKind: input.agentKind ?? null,
    }),
  chatConversationDetail: (conversationId: string) =>
    call<ChatConversationDetail>("chat_conversation_detail", { conversationId }),
  chatConversationUpdate: (
    conversationId: string,
    title: string,
    mode: string,
    engineKind: string,
    strategy?: string | null,
    agentKind?: string | null,
  ) =>
    call<ChatConversation>("chat_conversation_update", {
      conversationId,
      title,
      mode,
      engineKind,
      strategy: strategy ?? null,
      agentKind: agentKind ?? null,
    }),
  chatConversationDelete: (conversationId: string) =>
    call<void>("chat_conversation_delete", { conversationId }),
  chatSend: (conversationId: string, content: string, attachmentIds?: string[]) =>
    call<ChatMessage>("chat_send", {
      conversationId,
      content,
      attachmentIds: attachmentIds?.length ? attachmentIds : null,
    }),
  chatPlan: (conversationId: string, content: string) =>
    call<ChatMessage>("chat_plan", { conversationId, content }),
  chatOrchestrate: (conversationId: string, content: string) =>
    call<ChatMessage>("chat_orchestrate", { conversationId, content }),
  chatBuildScope: (projectId: string) =>
    call<{ target_dir: string; scope: string; command: string }>("chat_build_scope", {
      projectId,
    }),
  chatBuild: (conversationId: string, content: string, approvalId: string) =>
    call<ChatMessage>("chat_build", { conversationId, content, approvalId }),

  screenshotMonitors: () => call<MonitorInfo[]>("screenshot_monitors"),
  screenshotWindows: () => call<WindowInfo[]>("screenshot_windows"),
  screenshotCapture: (kind: "monitor" | "window", targetId?: number) =>
    call<ScreenshotCapture>("screenshot_capture", {
      kind,
      targetId: targetId ?? null,
    }),
  chatAttachmentSave: (
    conversationId: string,
    dataUrl: string,
    annotationsJson: string | null,
    width: number,
    height: number,
  ) =>
    call<ChatAttachment>("chat_attachment_save", {
      conversationId,
      dataUrl,
      annotationsJson,
      width,
      height,
    }),
  chatAttachmentImport: (conversationId: string, filename: string, dataUrl: string) =>
    call<ChatAttachment>("chat_attachment_import", { conversationId, filename, dataUrl }),
  chatAttachmentData: (attachmentId: string) =>
    call<string>("chat_attachment_data", { attachmentId }),

  skillsList: () => call<Skill[]>("skills_list"),
  skillsImportFolder: (path: string) =>
    call<Skill[]>("skills_import_folder", { path }),
  skillsImportZip: (path: string) => call<Skill[]>("skills_import_zip", { path }),
  skillsImportGit: (url: string, branch?: string) =>
    call<Skill[]>("skills_import_git", { url, branch: branch ?? null }),
  skillDetail: (skillId: string) =>
    call<SkillDetail>("skill_detail", { skillId }),
  skillDelete: (skillId: string) => call<void>("skill_delete", { skillId }),
  skillPickZip: () => call<string | null>("skill_pick_zip"),
  projectSkills: (projectId: string) =>
    call<ProjectSkill[]>("project_skills_list", { projectId }),
  projectSkillSet: (projectId: string, skillId: string, enabled: boolean) =>
    call<ProjectSkill>("project_skill_set", { projectId, skillId, enabled }),
  projectSkillMaterialize: (projectId: string, skillId: string, approvalId: string) =>
    call<SkillMaterializeResult>("project_skill_materialize", {
      projectId,
      skillId,
      approvalId,
    }),
  mcpStatus: () => call<McpStatus>("mcp_status"),

  databaseSchemas: (id: string) => call<string[]>("database_schemas", { id }),
  databaseSchemaCreate: (id: string, name: string) =>
    call<void>("database_schema_create", { id, name }),
  databaseUsers: (id: string) => call<string[]>("database_users", { id }),
  databaseUserCreate: (id: string, username: string, password: string) =>
    call<void>("database_user_create", { id, username, password }),
  databaseRoles: (id: string) => call<string[]>("database_roles", { id }),
  databaseRoleGrantScope: (id: string, username: string, role: string, grant: boolean) =>
    call<string>("database_role_grant_scope", { id, username, role, grant }),
  databaseRoleGrant: (
    id: string,
    username: string,
    role: string,
    grant: boolean,
    approvalId: string,
  ) => call<void>("database_role_grant", { id, username, role, grant, approvalId }),
  databaseRestore: (id: string, path: string, recreate: boolean) =>
    call<string>("database_restore", { id, path, recreate }),
  databaseBackup: (id: string) =>
    call<DatabaseBackupInfo>("database_backup", { id }),
  databaseBackups: (id: string) =>
    call<DatabaseBackupInfo[]>("database_backups", { id }),
  databaseEngines: () => call<DatabaseEngineInfo[]>("database_engines"),
  databaseVersions: (engine: string) =>
    call<string[]>("database_versions", { engine }),
  databaseInstances: () => call<DatabaseInstance[]>("database_instances"),
  databaseCreate: (input: {
    engine: string;
    version: string;
    port: number;
    databaseName: string;
    username: string;
    password?: string;
  }) =>
    call<DatabaseInstance>("database_create", {
      engine: input.engine,
      version: input.version,
      port: input.port,
      databaseName: input.databaseName,
      username: input.username,
      password: input.password || null,
    }),
  databaseAction: (id: string, action: "start" | "stop") =>
    call<DatabaseInstance>("database_action", { id, action }),
  databaseLogs: (id: string) => call<string>("database_logs", { id }),
  databaseCredential: (id: string) => call<string>("database_credential", { id }),
  databaseDelete: (id: string, dropData: boolean) =>
    call<void>("database_delete", { id, dropData }),
  localAdapters: () => call<LocalAdapter[]>("local_adapters"),
  localCatalog: (adapterId: string, includePrerelease = false) =>
    call<LocalCatalogVersion[]>("local_catalog", {
      adapterId,
      includePrerelease,
    }),
  localServices: () => call<LocalServiceView[]>("local_services_list"),
  localServiceInstall: (adapterId: string, version: string, port: number) =>
    call<LocalServiceView>("local_service_install", {
      adapterId,
      version,
      port,
    }),
  localServiceStart: (serviceId: string) =>
    call<LocalServiceView>("local_service_start", { serviceId }),
  localServiceStop: (serviceId: string) =>
    call<LocalServiceView>("local_service_stop", { serviceId }),
  localServiceRestart: (serviceId: string) =>
    call<LocalServiceView>("local_service_restart", { serviceId }),
  localServiceSetPort: (serviceId: string, port: number) =>
    call<LocalServiceView>("local_service_set_port", { serviceId, port }),
  localServiceCheckUpdates: (serviceId: string) =>
    call<LocalUpdateCheck>("local_service_check_updates", { serviceId }),
  localServiceUpdate: (serviceId: string, version: string) =>
    call<LocalServiceView>("local_service_update", { serviceId, version }),
  localServiceRollback: (serviceId: string) =>
    call<LocalServiceView>("local_service_rollback", { serviceId }),
  localServiceUninstallVersion: (serviceId: string, version: string) =>
    call<void>("local_service_uninstall_version", { serviceId, version }),
  localServiceLogs: (serviceId: string) =>
    call<LocalLogLine[]>("local_service_logs", { serviceId }),
  localServiceDelete: (serviceId: string) =>
    call<void>("local_service_delete", { serviceId }),

  gitAiCommitMessage: (projectId: string) =>
    call<string>("git_ai_commit_message", { projectId }),
  gitAiExplainDiff: (projectId: string) =>
    call<string>("git_ai_explain_diff", { projectId }),
  gitAiReviewStaged: (projectId: string) =>
    call<string>("git_ai_review_staged", { projectId }),
  gitAiPrDescription: (projectId: string, base: string) =>
    call<string>("git_ai_pr_description", { projectId, base }),
  gitAiConflictHelp: (projectId: string, path: string) =>
    call<string>("git_ai_conflict_help", { projectId, path }),

  requirements: () => call<RequirementRow[]>("requirements_list"),
  requirementsCheck: () => call<ToolReport[]>("requirements_check"),
  installPlan: (tool: string) => call<InstallPlan>("requirements_install_plan", { tool }),
  installScope: (tool: string) => call<string>("requirements_install_scope", { tool }),
  install: (tool: string, approvalId: string) =>
    call<string>("requirements_install", { tool, approvalId }),
  requirementsSetToolPath: (tool: string, path: string) =>
    call<ToolReport>("requirements_set_tool_path", { tool, path }),

  providers: () => call<Provider[]>("providers_list"),
  providerAdd: (kind: string, label: string, baseUrl?: string, apiKey?: string) =>
    call<Provider>("provider_add", {
      kind,
      label,
      baseUrl: baseUrl ?? null,
      apiKey: apiKey ?? null,
    }),
  providerTestDraft: (kind: string, baseUrl?: string, apiKey?: string) =>
    call<string[]>("provider_test_draft", {
      kind,
      baseUrl: baseUrl ?? null,
      apiKey: apiKey ?? null,
    }),
  providerTest: (providerId: string) => call<string[]>("provider_test", { providerId }),
  providerModels: (providerId: string) =>
    call<ProviderModel[]>("provider_models", { providerId }),
  providerSetModel: (providerId: string, modelId: string, purpose: string) =>
    call<void>("provider_set_model", { providerId, modelId, purpose }),
  providerDelete: (providerId: string) => call<void>("provider_delete", { providerId }),
  subagentsGet: () => call<SubagentsState>("subagents_get"),
  subagentsSetEnabled: (enabled: boolean) =>
    call<SubagentsState>("subagents_set_enabled", { enabled }),
  subagentCreate: (input: {
    name: string;
    role: string;
    providerId: string;
    modelId: string;
    systemPrompt?: string | null;
  }) =>
    call<AiSubagent>("subagent_create", {
      name: input.name,
      role: input.role,
      providerId: input.providerId,
      modelId: input.modelId,
      systemPrompt: input.systemPrompt ?? null,
    }),
  subagentUpdate: (input: {
    subagentId: string;
    name: string;
    role: string;
    providerId: string;
    modelId: string;
    systemPrompt?: string | null;
    enabled: boolean;
  }) =>
    call<void>("subagent_update", {
      subagentId: input.subagentId,
      name: input.name,
      role: input.role,
      providerId: input.providerId,
      modelId: input.modelId,
      systemPrompt: input.systemPrompt ?? null,
      enabled: input.enabled,
    }),
  subagentDelete: (subagentId: string) =>
    call<void>("subagent_delete", { subagentId }),

  agents: () => call<Agent[]>("agents_list"),
  agentPaths: () => call<string[]>("agent_paths_list"),
  agentPathSet: (kind: string, path: string) =>
    call<void>("agent_path_set", { kind, path }),
  agentsProbe: (cwd?: string) => call<Agent[]>("agents_probe", { cwd: cwd ?? null }),

  analysisRun: (projectId: string) =>
    call<AnalysisSummary>("analysis_run", { projectId }),
  analysisLatest: (projectId: string) =>
    call<Analysis | null>("analysis_latest", { projectId }),

  planGenerate: (projectId: string) => call<PlanView>("plan_generate", { projectId }),
  planGet: (projectId: string) => call<PlanView | null>("plan_get", { projectId }),
  planMessage: (projectId: string, instruction: string, strategy?: string) =>
    call<PlanView>("plan_message", {
      projectId,
      instruction,
      strategy: strategy ?? null,
    }),
  planApprove: (versionId: string) => call<void>("plan_approve", { versionId }),

  databaseSecretStoreStatus: () =>
    call<boolean>("database_secret_store_status"),
  endpointsScan: (projectId: string, force?: boolean) =>
    call<EndpointScanView>("endpoints_scan", {
      projectId,
      force: force ?? null,
    }),
  endpointsList: (projectId: string, activeOnly?: boolean) =>
    call<ApiEndpoint[]>("endpoints_list", {
      projectId,
      activeOnly: activeOnly ?? null,
    }),
  endpointTestRuns: (endpointId: string) =>
    call<EndpointTestRun[]>("endpoint_test_runs_list", { endpointId }),
  endpointTestRun: (input: {
    endpointId: string;
    baseUrl: string;
    pathParamsJson?: string;
    queryJson?: string;
    bodyJson?: string;
    credentialRef?: string;
    extraHeadersJson?: string;
    authProfileId?: string;
  }) =>
    call<EndpointTestResult>("endpoint_test_run", {
      endpointId: input.endpointId,
      baseUrl: input.baseUrl,
      pathParamsJson: input.pathParamsJson ?? null,
      queryJson: input.queryJson ?? null,
      bodyJson: input.bodyJson ?? null,
      credentialRef: input.credentialRef ?? null,
      extraHeadersJson: input.extraHeadersJson ?? null,
      authProfileId: input.authProfileId ?? null,
    }),
  endpointBatchSmoke: (
    projectId: string,
    baseUrl: string,
    authProfileId?: string,
  ) =>
    call<EndpointBatchResult[]>("endpoint_batch_smoke", {
      projectId,
      baseUrl,
      authProfileId: authProfileId ?? null,
    }),
  endpointsExportOpenApi: (projectId: string) =>
    call<string>("endpoints_export_openapi", { projectId }),
  endpointAuthProfiles: (projectId: string) =>
    call<ApiAuthProfile[]>("endpoint_auth_profiles_list", { projectId }),
  endpointAuthProfileSave: (input: {
    projectId: string;
    name: string;
    secret: string;
    headerName?: string;
    scheme?: string;
  }) =>
    call<ApiAuthProfile>("endpoint_auth_profile_save", {
      projectId: input.projectId,
      name: input.name,
      secret: input.secret,
      headerName: input.headerName ?? null,
      scheme: input.scheme ?? null,
    }),
  endpointAuthProfileDelete: (id: string) =>
    call<void>("endpoint_auth_profile_delete", { id }),
  databaseProfiles: () => call<DatabaseProfile[]>("database_profiles"),
  databaseEndpoints: (projectId: string) =>
    call<DatabaseEndpoint[]>("database_endpoint_list", { projectId }),
  databaseEndpointCreate: (input: {
    projectId: string;
    role: "source" | "target";
    engine: "mysql" | "postgres";
    host: string;
    port: number;
    databaseName: string;
    username: string;
    sslMode?: string;
    password?: string;
  }) =>
    call<DatabaseEndpoint>("database_endpoint_create", {
      projectId: input.projectId,
      role: input.role,
      engine: input.engine,
      host: input.host,
      port: input.port,
      databaseName: input.databaseName,
      username: input.username,
      sslMode: input.sslMode ?? null,
      password: input.password ?? null,
    }),
  databaseEndpointDelete: (id: string) =>
    call<void>("database_endpoint_delete", { id }),
  databaseEndpointTest: (projectId: string, endpointId: string) =>
    call<DatabaseConnectionTest>("database_endpoint_test", { projectId, endpointId }),
  databaseAnalysisRun: (
    projectId: string,
    sourceEndpointId: string,
    targetVersion: string,
  ) =>
    call<DatabaseAnalysisView>("database_analysis_run", {
      projectId,
      sourceEndpointId,
      targetVersion,
    }),
  databaseAnalysisLatest: (projectId: string) =>
    call<DatabaseAnalysisView | null>("database_analysis_latest", { projectId }),
  databaseFindings: (runId: string) =>
    call<DatabaseFinding[]>("database_findings_list", { runId }),
  databaseFindingDecide: (
    findingId: string,
    decision: "accepted" | "rejected" | "fixed" | "deviation",
    note?: string,
  ) =>
    call<void>("database_finding_decide", {
      findingId,
      decision,
      note: note ?? null,
    }),
  databasePlanGenerate: (
    projectId: string,
    sourceEndpointId: string,
    targetEndpointId: string | null,
    targetVersion: string,
  ) =>
    call<DatabasePlanView>("database_plan_generate", {
      projectId,
      sourceEndpointId,
      targetEndpointId,
      targetVersion,
    }),
  databasePlanGet: (projectId: string) =>
    call<DatabasePlanView | null>("database_plan_get", { projectId }),
  databasePlanApprove: (versionId: string) =>
    call<void>("database_plan_approve", { versionId }),
  databaseArtifacts: (runId: string) =>
    call<DatabaseArtifacts>("database_artifacts_generate", { runId }),
  databaseSchemaScope: (runId: string) =>
    call<string>("database_schema_scope", { runId }),
  databaseSchemaApply: (runId: string, approvalId: string) =>
    call<DatabaseValidation>("database_schema_apply", { runId, approvalId }),
  databaseWorktreeScope: (runId: string) =>
    call<string>("database_worktree_scope", { runId }),
  databaseWorktreePrepare: (runId: string, approvalId: string) =>
    call<DatabaseWorktree>("database_worktree_prepare", { runId, approvalId }),
  databaseDataScope: (runId: string) =>
    call<string>("database_data_scope", { runId }),
  databaseDataCopy: (runId: string, approvalId: string) =>
    call<DatabaseDataCopyReport>("database_data_copy", { runId, approvalId }),
  databaseSchemaVerify: (runId: string) =>
    call<DatabaseSchemaReport>("database_schema_verify", { runId }),
  databaseManualObjects: (runId: string) =>
    call<DatabaseManualObject[]>("database_manual_objects_list", { runId }),
  databaseManualObjectSave: (
    runId: string,
    objectType: string,
    objectName: string,
    targetSql: string,
  ) =>
    call<DatabaseManualObject>("database_manual_object_save", {
      runId,
      objectType,
      objectName,
      targetSql,
    }),
  databaseManualObjectScope: (runId: string, objectId: string) =>
    call<string>("database_manual_object_scope", { runId, objectId }),
  databaseManualObjectApply: (runId: string, objectId: string, approvalId: string) =>
    call<DatabaseManualObject>("database_manual_object_apply", {
      runId,
      objectId,
      approvalId,
    }),
  databaseHashScope: (runId: string) =>
    call<string>("database_hash_scope", { runId }),
  databaseVerifyData: (runId: string, approvalId: string) =>
    call<DatabaseDataHashReport>("database_verify_data", { runId, approvalId }),
  databaseAppTestScope: (runId: string) =>
    call<string>("database_app_test_scope", { runId }),
  databaseAppTests: (runId: string, approvalId: string) =>
    call<DatabaseValidation>("database_app_tests", { runId, approvalId }),
  databaseReplayScope: (
    runId: string,
    mysqlBase: string,
    postgresBase: string,
    scenariosJson: string,
  ) =>
    call<string>("database_replay_scope", {
      runId,
      mysqlBase,
      postgresBase,
      scenariosJson,
    }),
  databaseReplayRun: (
    runId: string,
    mysqlBase: string,
    postgresBase: string,
    scenariosJson: string,
    approvalId: string,
  ) =>
    call<{
      passed: boolean;
      total: number;
      passed_cases: number;
      summary: string;
      cases: unknown[];
    }>("database_replay_run", {
      runId,
      mysqlBase,
      postgresBase,
      scenariosJson,
      approvalId,
    }),
  databaseCutoverPrepare: (runId: string) =>
    call<DatabaseCutover>("database_cutover_prepare", { runId }),
  databaseCutoverRollback: (runId: string) =>
    call<DatabaseCutover>("database_cutover_rollback", { runId }),

  upgradePlan: (projectId: string) => call<UpgradeView>("upgrade_plan", { projectId }),
  upgradeStepScope: (projectId: string, stepIndex: number) =>
    call<string>("upgrade_step_scope", { projectId, stepIndex }),
  upgradeApply: (projectId: string, stepIndex: number, approvalId: string) =>
    call<UpgradeView>("upgrade_apply", { projectId, stepIndex, approvalId }),
  composerScope: (runId: string) =>
    call<string>("upgrade_composer_scope", { runId }),
  composerUpdate: (runId: string, approvalId: string) =>
    call<string>("upgrade_composer_update", { runId, approvalId }),

  conversionRun: (
    projectId: string,
    targetDir: string,
    controller?: string,
    strategy?: string,
  ) =>
    call<ConversionResult>("conversion_run", {
      projectId,
      targetDir,
      controller: controller ?? null,
      strategy: strategy ?? null,
    }),
  conversions: (runId: string) => call<ConversionRow[]>("conversion_list", { runId }),
  conversionCheckpoints: (runId: string) =>
    call<Checkpoint[]>("conversion_checkpoints", { runId }),
  conversionRevert: (checkpointId: string, approvalId: string) =>
    call<void>("conversion_revert", { checkpointId, approvalId }),
  conversionApprove: (conversionId: string) =>
    call<void>("conversion_approve", { conversionId }),

  compileScope: (targetDir: string) =>
    call<string>("validation_compile_scope", { targetDir }),
  compile: (targetDir: string, approvalId: string, projectId?: string) =>
    call<CompileReport>("validation_compile", {
      targetDir,
      approvalId,
      projectId: projectId ?? null,
    }),
  validationLevelScope: (targetDir: string, level: string) =>
    call<string>("validation_level_scope", { targetDir, level }),
  validationLevelRun: (
    targetDir: string,
    level: string,
    approvalId: string,
    projectId?: string,
  ) =>
    call<CompileReport>("validation_level_run", {
      targetDir,
      level,
      approvalId,
      projectId: projectId ?? null,
    }),
  compare: (
    expectedJson: string,
    actualJson: string,
    volatileKeys: string[] = [],
    acceptedPaths: string[] = [],
    ignoreBody = false,
    projectId?: string,
    targetDir?: string,
  ) =>
    call<Comparison>("validation_compare", {
      expectedJson,
      actualJson,
      volatileKeys,
      acceptedPaths,
      ignoreBody,
      projectId: projectId ?? null,
      targetDir: targetDir ?? null,
    }),
  validationGate: (projectId: string | null, targetDir: string) =>
    call<GateReport>("validation_gate", { projectId, targetDir }),
  validationSecurity: (projectId: string | null, targetDir: string) =>
    call<SecurityReport>("validation_security", { projectId, targetDir }),
flutterContract: (projectId: string, flutterDir: string, rustTargetDir?: string) =>
    call<FlutterReport>("flutter_contract", {
      projectId,
      flutterDir,
      rustTargetDir: rustTargetDir ?? null,
    }),
  validationApiContract: (projectId: string, targetDir: string) =>
    call<ApiCompatibilityReport>("validation_api_contract", { projectId, targetDir }),
  validationReplayScope: (
    phpBase: string,
    rustBase: string,
    scenariosJson: string,
    volatileKeys: string[] = [],
    acceptedPaths: string[] = [],
    ignoreBody = false,
  ) =>
    call<string>("validation_replay_scope", {
      phpBase,
      rustBase,
      scenariosJson,
      volatileKeys,
      acceptedPaths,
      ignoreBody,
    }),
  validationReplayRun: (
    projectId: string | null,
    phpBase: string,
    rustBase: string,
    scenariosJson: string,
    approvalId: string,
    targetDir?: string,
    volatileKeys: string[] = [],
    acceptedPaths: string[] = [],
    ignoreBody = false,
  ) =>
    call<ReplayReport>("validation_replay_run", {
      projectId,
      phpBase,
      rustBase,
      scenariosJson,
      approvalId,
      targetDir: targetDir ?? null,
      volatileKeys,
      acceptedPaths,
      ignoreBody,
    }),

  powerStatus: () => call<PowerStatus>("power_status"),
  powerSet: (preventSleep: boolean, shutdownWhenDone: boolean, confirm: boolean) =>
    call<void>("power_set", { preventSleep, shutdownWhenDone, confirm }),
  powerCancelShutdown: () => call<void>("power_cancel_shutdown"),
  pluginsScan: (root: string) => call<PluginReport>("plugins_scan", { root }),
  report: (runId: string, format: string) =>
    call<ReportResult>("report_generate", { runId, format }),

  approvalCreate: (kind: string, scopeJson: string, runId?: string) =>
    call<Approval>("approval_create", { kind, scopeJson, runId: runId ?? null }),
  approvalDecide: (id: string, approved: boolean) =>
    call<void>("approval_decide", { id, approved }),
  approvalList: (limit = 50) => call<Approval[]>("approval_list", { limit }),
};

/// Creates an approval and records the user's decision. Call only after the
/// confirmation dialog has been accepted by the person using the app.
export async function approveScope(kind: string, scope: string): Promise<Approval> {
  const approval = await api.approvalCreate(kind, scope);
  await api.approvalDecide(approval.id, true);
  return { ...approval, state: "approved" };
}

function canonicalValue(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map(canonicalValue);
  }
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>)
        .filter(([, item]) => item !== undefined)
        .sort(([left], [right]) => left.localeCompare(right))
        .map(([key, item]) => [key, canonicalValue(item)]),
    );
  }
  return value;
}

/// Approval scopes are hashed by the Rust backend using serde_json's sorted
/// object keys. Canonicalize the same way so both hashes match.
export async function approveAction(
  kind: string,
  scope: Record<string, unknown>,
): Promise<Approval> {
  return approveScope(kind, JSON.stringify(canonicalValue(scope)));
}





