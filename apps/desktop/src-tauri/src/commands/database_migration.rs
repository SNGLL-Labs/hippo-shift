use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use forge_core::{domain::ValidationVerdict, ids::new_id, time::now_iso};
use forge_dbport::{
    DatabaseAnalysis, TargetDatabaseProfile, analyze_with_catalog, build_artifacts, build_plan,
    data::{
        DataCopyTable, copy_line, copy_script, copy_tables, mysql_select_body, truncate_all_script,
    },
    ddl::target_index_name,
    mysql::{MysqlConnection, inspect},
    parse_server_version_num,
    verify::{CanonicalHasher, source_json_query, target_json_query},
};
use forge_laravel::ProjectAnalysis;
use forge_platform::{
    CommandSpec,
    fsx::{atomic_write, safe_file_stem, sha256_bytes},
    git::Git,
    process,
};
use forge_storage::models::{
    DatabaseCutoverRow, DatabaseEndpointRow, DatabaseFindingRow, DatabaseManualObjectRow,
    DatabaseMigrationRow, DatabaseValidationRow, NewPhase, NewTask, PhaseRow, PlanVersionRow,
    RunRow, TaskRow,
};
use forge_validation::{Normalization, compare};
use serde::Serialize;
use tauri::State;

use crate::{
    commands::{
        helpers::{delete_secret, fail, read_secret, require_approval, store_secret},
        migration::{ReplayCase, ReplayReport, replay_base, replay_response, replay_scenarios},
    },
    state::AppState,
};

const MAX_PERSISTED_OUTPUT: usize = 16_384;

fn bounded_output(text: &str) -> String {
    forge_core::redact::bounded_redacted(text.trim(), MAX_PERSISTED_OUTPUT)
}

macro_rules! try_run {
    ($state:expr, $run:expr, $expr:expr) => {
        match $expr {
            Ok(value) => value,
            Err(error) => {
                let _ = $state
                    .db
                    .run_update_state(&$run.id, "failed", Some(&error))
                    .await;
                return Err(error);
            }
        }
    };
}

const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;

struct SnapshotSink<'a> {
    tables: &'a [DataCopyTable],
    data_dir: &'a Path,
    current: Option<usize>,
    writer: Option<BufWriter<File>>,
    rows: Vec<i64>,
    error: Option<String>,
    pending: Vec<u8>,
}

impl SnapshotSink<'_> {
    fn on_line(&mut self, line: &str) {
        if self.error.is_some() || line.is_empty() {
            return;
        }
        let mut fields = line.split('\t');
        if fields.next() == Some("HIPPO_SECTION") {
            if let Some(mut previous) = self.writer.take()
                && let Err(error) = previous.flush()
            {
                self.error = Some(format!("flushing copy file: {error}"));
                return;
            }
            let index = fields.next().unwrap_or("");
            match index.parse::<usize>() {
                Ok(index) if index < self.tables.len() => {
                    self.current = Some(index);
                    let path = self
                        .data_dir
                        .join(format!("{}.copy", safe_file_stem(&self.tables[index].name)));
                    match File::create(&path) {
                        Ok(file) => self.writer = Some(BufWriter::new(file)),
                        Err(error) => {
                            self.error = Some(format!(
                                "creating copy file for {}: {error}",
                                self.tables[index].name
                            ));
                        }
                    }
                }
                _ => {
                    self.error = Some("invalid snapshot section marker".to_string());
                }
            }
            return;
        }
        let Some(index) = self.current else {
            self.error = Some("data received before snapshot section".to_string());
            return;
        };
        match copy_line(line, &self.tables[index]) {
            Ok(row) => match self.writer.as_mut() {
                Some(writer) => {
                    if let Err(error) = writeln!(writer, "{row}") {
                        self.error = Some(format!(
                            "writing copy file for {}: {error}",
                            self.tables[index].name
                        ));
                    } else {
                        self.rows[index] += 1;
                    }
                }
                None => {
                    self.error = Some("copy writer is not open".to_string());
                }
            },
            Err(error) => {
                self.error = Some(format!(
                    "decoding row for {}: {error}",
                    self.tables[index].name
                ));
            }
        }
    }

    fn feed(&mut self, chunk: &[u8], is_stderr: bool) {
        if is_stderr || self.error.is_some() {
            return;
        }
        self.pending.extend_from_slice(chunk);
        while let Some(position) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line_bytes: Vec<u8> = self.pending.drain(..=position).collect();
            line_bytes.pop();
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes).into_owned();
            self.on_line(&line);
            if self.error.is_some() {
                return;
            }
        }
        if self.pending.len() > MAX_LINE_BYTES {
            self.error = Some(format!(
                "output line exceeds the {MAX_LINE_BYTES}-byte safety limit"
            ));
        }
    }

    fn finish(&mut self) {
        if self.error.is_none() && !self.pending.is_empty() {
            let line = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            self.on_line(&line);
        }
    }
}

struct HashSink {
    hasher: CanonicalHasher,
    error: Option<String>,
    pending: Vec<u8>,
}

impl HashSink {
    fn new(hasher: CanonicalHasher) -> Self {
        Self {
            hasher,
            error: None,
            pending: Vec::new(),
        }
    }

    fn feed(&mut self, chunk: &[u8], is_stderr: bool) {
        if is_stderr || self.error.is_some() {
            return;
        }
        self.pending.extend_from_slice(chunk);
        while let Some(position) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line_bytes: Vec<u8> = self.pending.drain(..=position).collect();
            line_bytes.pop();
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes).into_owned();
            if let Err(error) = self.hasher.update_line(&line) {
                self.error = Some(error.to_string());
                return;
            }
        }
        if self.pending.len() > MAX_LINE_BYTES {
            self.error = Some(format!(
                "output line exceeds the {MAX_LINE_BYTES}-byte safety limit"
            ));
        }
    }

    fn finish(&mut self) {
        if self.error.is_none() && !self.pending.is_empty() {
            let line = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            if let Err(error) = self.hasher.update_line(&line) {
                self.error = Some(error.to_string());
            }
        }
    }
}

fn safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseAnalysisView {
    pub run: RunRow,
    pub analysis: DatabaseAnalysis,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabasePlanView {
    pub run: RunRow,
    pub version: PlanVersionRow,
    pub phases: Vec<PhaseRow>,
    pub tasks: Vec<TaskRow>,
    pub migration: Option<DatabaseMigrationRow>,
    pub blockers: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseConnectionTest {
    pub state: String,
    pub version: Option<String>,
    pub target_profile: Option<String>,
    pub extensions: Vec<String>,
    pub can_create: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseWorktreeView {
    pub worktree: String,
    pub branch: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseCutoverView {
    pub state: String,
    pub checks: Vec<String>,
    pub runbook: String,
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseSchemaReport {
    pub tables: usize,
    pub columns: usize,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseDataHashReport {
    pub tables: usize,
    pub state: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseDataCopyReport {
    pub tables: usize,
    pub rows: i64,
    pub state: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DatabaseArtifactsView {
    pub run_id: String,
    pub migration_id: Option<String>,
    pub schema_sql: String,
    pub baseline_migration: String,
    pub report_markdown: String,
    pub files: Vec<String>,
    pub code_changes: usize,
    pub blockers: usize,
}

fn valid_role(role: &str) -> Result<(), String> {
    if matches!(role, "source" | "target") {
        Ok(())
    } else {
        Err("role must be source or target".into())
    }
}

fn valid_engine(engine: &str) -> Result<(), String> {
    if matches!(engine, "mysql" | "postgres") {
        Ok(())
    } else {
        Err("engine must be mysql or postgres".into())
    }
}

fn endpoint_for_project(
    endpoints: Vec<DatabaseEndpointRow>,
    id: &str,
    project_id: &str,
) -> Result<DatabaseEndpointRow, String> {
    endpoints
        .into_iter()
        .find(|endpoint| endpoint.id == id && endpoint.project_id == project_id)
        .ok_or_else(|| format!("database endpoint {id} was not found for this project"))
}

async fn latest_laravel_analysis(
    state: &AppState,
    project_id: &str,
) -> Result<ProjectAnalysis, String> {
    for run in state
        .db
        .run_list(Some(project_id))
        .await
        .map_err(fail)?
        .into_iter()
        .filter(|run| run.kind == "analysis")
    {
        if let Some((_, payload)) = state.db.analysis_latest(&run.id).await.map_err(fail)? {
            return serde_json::from_str(&payload).map_err(fail);
        }
    }
    Err("no completed Laravel analysis found; run Project Analysis first".into())
}

async fn latest_database_analysis(
    state: &AppState,
    project_id: &str,
) -> Result<(RunRow, DatabaseAnalysis), String> {
    for run in state
        .db
        .run_list(Some(project_id))
        .await
        .map_err(fail)?
        .into_iter()
        .filter(|run| run.kind == "db_analysis")
    {
        if let Some((_, payload)) = state.db.analysis_latest(&run.id).await.map_err(fail)? {
            let analysis = serde_json::from_str::<DatabaseAnalysis>(&payload).map_err(fail)?;
            return Ok((run, analysis));
        }
    }
    Err("no database analysis found; run the portability analysis first".into())
}

async fn require_approved_database_plan(state: &AppState, run: &RunRow) -> Result<(), String> {
    let version_id = run
        .plan_version_id
        .as_deref()
        .ok_or_else(|| "generate a database plan first".to_string())?;
    let version = state
        .db
        .plan_version_get(version_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database plan version not found".to_string())?;
    if version.approved_at.is_none() {
        return Err("approve the database plan before applying changes".into());
    }
    Ok(())
}

async fn database_plan_for_project(
    state: &AppState,
    project_id: &str,
) -> Result<Option<DatabasePlanView>, String> {
    for run in state
        .db
        .run_list(Some(project_id))
        .await
        .map_err(fail)?
        .into_iter()
        .filter(|run| run.kind == "db_migration" && run.plan_version_id.is_some())
    {
        let version_id = run.plan_version_id.clone().unwrap_or_default();
        let Some(version) = state.db.plan_version_get(&version_id).await.map_err(fail)? else {
            continue;
        };
        let migration = state
            .db
            .database_migration_for_run(&run.id)
            .await
            .map_err(fail)?;
        let blockers = migration
            .as_ref()
            .and_then(|row| serde_json::from_str::<serde_json::Value>(&row.options_json).ok())
            .and_then(|value| value.get("blockers").and_then(serde_json::Value::as_u64))
            .unwrap_or_default() as usize;
        return Ok(Some(DatabasePlanView {
            phases: state.db.phases_list(&version.id).await.map_err(fail)?,
            tasks: state.db.tasks_list(&version.id).await.map_err(fail)?,
            version,
            migration,
            blockers,
            run,
        }));
    }
    Ok(None)
}

#[tauri::command]
pub fn database_secret_store_status() -> bool {
    crate::commands::helpers::secret_store_available()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn database_endpoint_create(
    state: State<'_, AppState>,
    project_id: String,
    role: String,
    engine: String,
    host: String,
    port: i64,
    database_name: String,
    username: String,
    ssl_mode: Option<String>,
    password: Option<String>,
) -> Result<DatabaseEndpointRow, String> {
    valid_role(&role)?;
    valid_engine(&engine)?;
    if host.trim().is_empty() || database_name.trim().is_empty() || username.trim().is_empty() {
        return Err("host, database and username are required".into());
    }
    if !(1..=65535).contains(&port) {
        return Err("port must be between 1 and 65535".into());
    }
    if [&host, &database_name, &username]
        .iter()
        .any(|field| field.chars().any(|character| character.is_control()))
    {
        return Err("host, database and username must not contain control characters".into());
    }
    let ssl_mode_value = ssl_mode.as_deref().unwrap_or("prefer");
    let allowed_ssl: &[&str] = match engine.as_str() {
        "postgres" => &[
            "disable",
            "allow",
            "prefer",
            "require",
            "verify-ca",
            "verify-full",
        ],
        _ => &["disabled", "prefer", "require", "verify-ca", "verify-full"],
    };
    if !allowed_ssl.contains(&ssl_mode_value) {
        return Err("ssl_mode is not supported for this engine".into());
    }
    let id = new_id();
    if let Some(password) = password.as_deref().filter(|value| !value.is_empty()) {
        store_secret(&id, password)?;
    }
    let row = state
        .db
        .database_endpoint_create(
            &id,
            &project_id,
            &role,
            &engine,
            host.trim(),
            port,
            database_name.trim(),
            username.trim(),
            ssl_mode_value,
            password
                .as_deref()
                .filter(|value| !value.is_empty())
                .map(|_| id.as_str()),
        )
        .await
        .map_err(fail);
    if row.is_err() {
        delete_secret(&id);
    }
    row
}

#[tauri::command]
pub async fn database_endpoint_list(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<DatabaseEndpointRow>, String> {
    state
        .db
        .database_endpoint_list(&project_id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn database_endpoint_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.database_endpoint_delete(&id).await.map_err(fail)?;
    delete_secret(&id);
    Ok(())
}

fn command_env(spec: CommandSpec, password: Option<&str>, key: &str) -> CommandSpec {
    match password {
        Some(value) => spec.env(key, value),
        None => spec,
    }
}

fn mysql_test_spec(endpoint: &DatabaseEndpointRow, password: Option<&str>) -> CommandSpec {
    let spec = CommandSpec::new("mysql")
        .args([
            "--connect-timeout=8",
            "-h",
            &endpoint.host,
            "-P",
            &endpoint.port.to_string(),
            "-u",
            &endpoint.username,
            "-D",
            &endpoint.database_name,
            "-N",
            "-B",
            "-e",
            "SELECT VERSION(), @@sql_mode, @@lower_case_table_names, @@character_set_server, @@collation_server",
        ])
        .timeout(20);
    command_env(spec, password, "MYSQL_PWD")
}

fn postgres_test_spec(endpoint: &DatabaseEndpointRow, password: Option<&str>) -> CommandSpec {
    let spec = CommandSpec::new("psql")
        .args([
            "-h",
            &endpoint.host,
            "-p",
            &endpoint.port.to_string(),
            "-U",
            &endpoint.username,
            "-d",
            &endpoint.database_name,
            "-At",
            "-F",
            "\t",
            "-v",
            "ON_ERROR_STOP=1",
            "-c",
            "SELECT version(), current_setting('server_version_num'), current_setting('server_encoding')",
        ])
        .timeout(20)
        .env("PGSSLMODE", &endpoint.ssl_mode);
    command_env(spec, password, "PGPASSWORD")
}

#[tauri::command]
pub async fn database_endpoint_test(
    state: State<'_, AppState>,
    project_id: String,
    endpoint_id: String,
) -> Result<DatabaseConnectionTest, String> {
    let endpoints = state
        .db
        .database_endpoint_list(&project_id)
        .await
        .map_err(fail)?;
    let endpoint = endpoint_for_project(endpoints, &endpoint_id, &project_id)?;
    let password = read_secret(&endpoint.id);
    let spec = if endpoint.engine == "mysql" {
        mysql_test_spec(&endpoint, password.as_deref())
    } else {
        postgres_test_spec(&endpoint, password.as_deref())
    };
    let output = process::run_bounded(&spec, 64 * 1024).await.map_err(fail)?;
    let at = now_iso();
    if !output.success {
        state
            .db
            .database_endpoint_set_test(&endpoint.id, "failed", &at)
            .await
            .map_err(fail)?;
        return Err(format!(
            "{} connection failed: {}",
            endpoint.engine,
            bounded_output(&output.combined())
        ));
    }

    let text = output.stdout.trim().to_string();
    let mut target_profile = None;
    let mut extensions = Vec::new();
    let mut can_create = false;
    if endpoint.engine == "mysql" {
        let version = text.split_whitespace().next().unwrap_or_default();
        if !(version.starts_with("8.0.") || version.starts_with("8.4.")) {
            state
                .db
                .database_endpoint_set_test(&endpoint.id, "failed", &at)
                .await
                .map_err(fail)?;
            return Err(format!(
                "MySQL server version {version} is not supported; use MySQL 8.0 or 8.4"
            ));
        }
    }
    if endpoint.engine == "postgres" {
        let Some(version_num) = parse_server_version_num(&text) else {
            state
                .db
                .database_endpoint_set_test(&endpoint.id, "failed", &at)
                .await
                .map_err(fail)?;
            return Err(
                "could not determine the PostgreSQL server version from psql output".into(),
            );
        };
        let profile = if (180000..=180999).contains(&version_num) {
            "18"
        } else if (190000..=190999).contains(&version_num) {
            "19"
        } else {
            state
                .db
                .database_endpoint_set_test(&endpoint.id, "failed", &at)
                .await
                .map_err(fail)?;
            return Err(format!(
                "PostgreSQL server version {version_num} is not in a supported profile"
            ));
        };
        target_profile = Some(profile.to_string());
        let password = password.as_deref();
        let mut extension_spec = CommandSpec::new("psql")
            .args([
                "-h",
                &endpoint.host,
                "-p",
                &endpoint.port.to_string(),
                "-U",
                &endpoint.username,
                "-d",
                &endpoint.database_name,
                "-At",
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
                "SELECT name FROM pg_available_extensions ORDER BY name",
            ])
            .timeout(20)
            .env("PGSSLMODE", &endpoint.ssl_mode);
        extension_spec = command_env(extension_spec, password, "PGPASSWORD");
        let extension_output = process::run_bounded(&extension_spec, 64 * 1024)
            .await
            .map_err(fail)?;
        if extension_output.success {
            extensions = extension_output
                .stdout
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(ToString::to_string)
                .collect();
        }
        let mut privilege_spec = CommandSpec::new("psql")
            .args([
                "-h",
                &endpoint.host,
                "-p",
                &endpoint.port.to_string(),
                "-U",
                &endpoint.username,
                "-d",
                &endpoint.database_name,
                "-At",
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
                "SELECT has_database_privilege(current_user, current_database(), 'CREATE')",
            ])
            .timeout(20)
            .env("PGSSLMODE", &endpoint.ssl_mode);
        privilege_spec = command_env(privilege_spec, password, "PGPASSWORD");
        can_create = process::run_bounded(&privilege_spec, 16 * 1024)
            .await
            .map(|output| output.success && output.stdout.trim() == "t")
            .unwrap_or(false);
    }
    state
        .db
        .database_endpoint_set_test(&endpoint.id, "ok", &at)
        .await
        .map_err(fail)?;
    Ok(DatabaseConnectionTest {
        state: "ok".into(),
        version: Some(text),
        target_profile,
        extensions,
        can_create,
        detail: "Connection succeeded with read-only probing.".into(),
    })
}

#[tauri::command]
pub async fn database_analysis_run(
    state: State<'_, AppState>,
    project_id: String,
    source_endpoint_id: String,
    target_version: String,
) -> Result<DatabaseAnalysisView, String> {
    let project = state
        .db
        .project_get(&project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    let analysis = latest_laravel_analysis(&state, &project_id).await?;
    let endpoints = state
        .db
        .database_endpoint_list(&project_id)
        .await
        .map_err(fail)?;
    let source = endpoint_for_project(endpoints, &source_endpoint_id, &project_id)?;
    if source.role != "source" || source.engine != "mysql" {
        return Err("select a source endpoint with role=source and engine=mysql".into());
    }
    let profile = TargetDatabaseProfile::embedded(&target_version).map_err(fail)?;
    let root = PathBuf::from(&project.resolved_path);
    let source_password = read_secret(&source.id)
        .ok_or_else(|| "the source database password is not available".to_string())?;
    let run = state
        .db
        .run_create(&project_id, "db_analysis", None)
        .await
        .map_err(fail)?;
    state
        .db
        .run_update_state(&run.id, "running", None)
        .await
        .map_err(fail)?;
    let connection = MysqlConnection {
        host: &source.host,
        port: source.port,
        database: &source.database_name,
        username: &source.username,
        password: &source_password,
    };
    let catalog = match inspect(&connection).await {
        Ok(catalog) => catalog,
        Err(error) => {
            state
                .db
                .run_update_state(&run.id, "failed", Some(&error.to_string()))
                .await
                .map_err(fail)?;
            return Err(format!("live MySQL catalog inspection failed: {error}"));
        }
    };
    let catalog_payload = try_run!(state, run, serde_json::to_string(&catalog).map_err(fail));
    try_run!(
        state,
        run,
        state
            .db
            .database_snapshot_save(
                &run.id,
                "mysql_catalog",
                &catalog.fingerprint(),
                &catalog_payload,
            )
            .await
            .map_err(fail)
    );
    let result = try_run!(
        state,
        run,
        analyze_with_catalog(&root, &analysis, &target_version, Some(&catalog)).map_err(fail)
    );
    let payload = try_run!(state, run, serde_json::to_string(&result).map_err(fail));
    try_run!(
        state,
        run,
        state
            .db
            .analysis_insert(&run.id, &payload)
            .await
            .map_err(fail)
    );

    let objects = result
        .objects
        .iter()
        .map(|object| {
            (
                object.id.clone(),
                object.object_type.clone(),
                object.name.clone(),
                object.target_name.clone(),
                object.status.clone(),
                object.risk.clone(),
                serde_json::to_string(object).unwrap_or_else(|_| "{}".into()),
            )
        })
        .collect::<Vec<_>>();
    try_run!(
        state,
        run,
        state
            .db
            .database_objects_replace(&run.id, &objects)
            .await
            .map_err(fail)
    );
    let findings = result
        .findings
        .iter()
        .map(|finding| {
            (
                finding.id.clone(),
                finding.object_name.clone(),
                finding.rule_id.clone(),
                finding.severity.clone(),
                finding.title.clone(),
                finding.detail.clone(),
                finding.file.clone(),
                finding.line.map(i64::from),
                finding.proposed_fix.clone(),
            )
        })
        .collect::<Vec<_>>();
    try_run!(
        state,
        run,
        state
            .db
            .database_findings_replace(&run.id, &findings)
            .await
            .map_err(fail)
    );
    state
        .db
        .run_update_state(&run.id, "completed", None)
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.analysis",
            Some(run.id.as_str()),
            None,
            &format!(
                "{} tables, {} blockers, target {}{}",
                result.summary.tables,
                result.summary.blockers,
                profile.version,
                if profile.preview { " (preview)" } else { "" }
            ),
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseAnalysisView {
        run,
        analysis: result,
    })
}

#[tauri::command]
pub async fn database_analysis_latest(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Option<DatabaseAnalysisView>, String> {
    match latest_database_analysis(&state, &project_id).await {
        Ok((run, analysis)) => Ok(Some(DatabaseAnalysisView { run, analysis })),
        Err(_) => Ok(None),
    }
}

#[tauri::command]
pub async fn database_findings_list(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Vec<DatabaseFindingRow>, String> {
    state.db.database_findings_list(&run_id).await.map_err(fail)
}

#[tauri::command]
pub async fn database_finding_decide(
    state: State<'_, AppState>,
    finding_id: String,
    decision: String,
    note: Option<String>,
) -> Result<(), String> {
    if !matches!(
        decision.as_str(),
        "accepted" | "rejected" | "fixed" | "deviation"
    ) {
        return Err("decision must be accepted, rejected, fixed or deviation".into());
    }
    state
        .db
        .database_finding_decide(&finding_id, &decision, note.as_deref())
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.finding.decide",
            Some(finding_id.as_str()),
            None,
            &format!("{decision}: {}", note.unwrap_or_default()),
        )
        .await
        .map_err(fail)?;
    Ok(())
}

fn phases_from_database_plan(draft: &forge_dbport::DatabasePlanDraft) -> Vec<NewPhase> {
    draft
        .phases
        .iter()
        .map(|phase| NewPhase {
            name: phase.name.clone(),
            weight: phase.weight,
            tasks: phase
                .tasks
                .iter()
                .map(|task| NewTask {
                    id: task.id.clone(),
                    kind: task.kind.clone(),
                    title: task.title.clone(),
                    source_file: task.source_file.clone(),
                    target_files: task.target_files.clone(),
                    depends_on: task.depends_on.clone(),
                    complexity: Some(task.complexity.clone()),
                    risk: Some(task.risk.clone()),
                })
                .collect(),
        })
        .collect()
}

#[tauri::command]
pub async fn database_plan_generate(
    state: State<'_, AppState>,
    project_id: String,
    source_endpoint_id: String,
    target_endpoint_id: Option<String>,
    target_version: String,
) -> Result<DatabasePlanView, String> {
    let endpoints = state
        .db
        .database_endpoint_list(&project_id)
        .await
        .map_err(fail)?;
    let _source = endpoint_for_project(endpoints.clone(), &source_endpoint_id, &project_id)?;
    if let Some(target_id) = target_endpoint_id.as_deref() {
        let _target = endpoint_for_project(endpoints, target_id, &project_id)?;
    }
    let (_, analysis) = latest_database_analysis(&state, &project_id).await?;
    if analysis.target_profile != target_version {
        return Err(format!(
            "the stored analysis targets PostgreSQL {}; run analysis for {} first",
            analysis.target_profile, target_version
        ));
    }
    let draft = build_plan(&analysis);
    let phases = phases_from_database_plan(&draft);
    let payload = draft.payload().map_err(fail)?;
    let run = state
        .db
        .run_create(&project_id, "db_migration", None)
        .await
        .map_err(fail)?;
    state
        .db
        .run_set_strategy(&run.id, "database")
        .await
        .map_err(fail)?;
    let options = serde_json::json!({
        "blockers": draft.blockers,
        "target_version": target_version,
        "source_endpoint_id": source_endpoint_id,
        "target_endpoint_id": target_endpoint_id,
    })
    .to_string();
    let migration = state
        .db
        .database_migration_create(
            &run.id,
            &project_id,
            Some(&source_endpoint_id),
            target_endpoint_id.as_deref(),
            &analysis.source_version,
            &target_version,
            &analysis.source_fingerprint,
            &options,
        )
        .await
        .map_err(fail)?;
    let version = state
        .db
        .plan_create(&run.id, &payload, &phases)
        .await
        .map_err(fail)?;
    state
        .db
        .run_set_plan_version(&run.id, &version.id)
        .await
        .map_err(fail)?;
    state
        .db
        .run_update_state(&run.id, "paused", None)
        .await
        .map_err(fail)?;
    let refreshed = state
        .db
        .run_get(&run.id)
        .await
        .map_err(fail)?
        .unwrap_or(run);
    Ok(DatabasePlanView {
        phases: state.db.phases_list(&version.id).await.map_err(fail)?,
        tasks: state.db.tasks_list(&version.id).await.map_err(fail)?,
        version,
        run: refreshed,
        migration: Some(migration),
        blockers: draft.blockers,
    })
}

#[tauri::command]
pub async fn database_plan_approve(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<(), String> {
    let version = state
        .db
        .plan_version_get(&version_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database plan version not found".to_string())?;
    if version.approved_at.is_some() {
        return Ok(());
    }
    let run = state
        .db
        .run_for_plan_version(&version_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database plan is not linked to a run".to_string())?;
    if run.kind != "db_migration" {
        return Err("this command only approves database portability plans".into());
    }
    let migration = state
        .db
        .database_migration_for_run(&run.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration record is missing".to_string())?;
    let analysis_run = state
        .db
        .run_list(Some(&run.project_id))
        .await
        .map_err(fail)?
        .into_iter()
        .find(|candidate| candidate.kind == "db_analysis")
        .ok_or_else(|| "database analysis run is missing".to_string())?;
    let unresolved = state
        .db
        .database_findings_list(&analysis_run.id)
        .await
        .map_err(fail)?
        .into_iter()
        .filter(|finding| {
            finding.severity == "blocker"
                && !matches!(
                    finding.decision.as_str(),
                    "accepted" | "fixed" | "deviation"
                )
        })
        .count();
    if unresolved > 0 {
        return Err(format!(
            "the database plan has {unresolved} unresolved blocker(s); accept, fix or record each as a deviation first"
        ));
    }
    state
        .db
        .plan_approve(&version_id, "user")
        .await
        .map_err(fail)?;
    state
        .db
        .database_migration_set_state(&migration.id, "approved")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.plan.approve",
            Some(version_id.as_str()),
            None,
            "approved",
        )
        .await
        .map_err(fail)?;
    Ok(())
}

#[tauri::command]
pub async fn database_plan_get(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Option<DatabasePlanView>, String> {
    database_plan_for_project(&state, &project_id).await
}

#[tauri::command]
pub async fn database_artifacts_generate(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<DatabaseArtifactsView, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    let Some(version_id) = &run.plan_version_id else {
        return Err("generate a database plan first".into());
    };
    let version = state
        .db
        .plan_version_get(version_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database plan version not found".to_string())?;
    if version.approved_at.is_none() {
        return Err("approve the database plan before generating artifacts".into());
    }
    let migration = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?;
    if let Some(migration) = &migration
        && migration.source_fingerprint.is_empty()
    {
        return Err("database migration has no source fingerprint".into());
    }
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let bundle = build_artifacts(&analysis);
    let folder = state.paths.runs_dir.join(&run_id).join("database");
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let schema_path = folder.join("schema.sql");
    let baseline_path = folder.join("0001_01_01_000000_create_postgresql_baseline.php");
    let report_path = folder.join("report.md");
    let changes_path = folder.join("code-changes.json");
    atomic_write(&schema_path, bundle.schema_sql.as_bytes()).map_err(fail)?;
    atomic_write(&baseline_path, bundle.baseline_migration.as_bytes()).map_err(fail)?;
    atomic_write(&report_path, bundle.report_markdown.as_bytes()).map_err(fail)?;
    let changes = serde_json::to_vec_pretty(&bundle.code_changes).map_err(fail)?;
    atomic_write(&changes_path, &changes).map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.artifacts",
            Some(run_id.as_str()),
            None,
            &format!("{} code changes", bundle.code_changes.len()),
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseArtifactsView {
        run_id,
        migration_id: migration.map(|row| row.id),
        schema_sql: bundle.schema_sql,
        baseline_migration: bundle.baseline_migration,
        report_markdown: bundle.report_markdown,
        files: vec![
            schema_path.to_string_lossy().to_string(),
            baseline_path.to_string_lossy().to_string(),
            report_path.to_string_lossy().to_string(),
            changes_path.to_string_lossy().to_string(),
        ],
        code_changes: bundle.code_changes.len(),
        blockers: bundle.blockers,
    })
}

fn schema_path(state: &AppState, run_id: &str) -> PathBuf {
    state
        .paths
        .runs_dir
        .join(run_id)
        .join("database")
        .join("schema.sql")
}

fn schema_scope(
    run_id: &str,
    endpoint: &forge_storage::models::DatabaseEndpointRow,
    schema: &str,
) -> String {
    serde_json::json!({
        "kind": "database_schema_apply",
        "run": run_id,
        "endpoint": endpoint.id,
        "database": endpoint.database_name,
        "schema_sha256": sha256_bytes(schema.as_bytes()),
    })
    .to_string()
}

#[tauri::command]
pub async fn database_schema_scope(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let migration = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration not found".to_string())?;
    let target_id = migration
        .target_endpoint_id
        .ok_or_else(|| "save and select a PostgreSQL target endpoint first".to_string())?;
    let target = state
        .db
        .database_endpoint_get(&target_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "target endpoint not found".to_string())?;
    if target.role != "target" || target.engine != "postgres" {
        return Err("the migration target must be a role=target PostgreSQL endpoint".into());
    }
    let schema = std::fs::read_to_string(schema_path(&state, &run_id))
        .map_err(|error| format!("generate artifacts first: {error}"))?;
    Ok(schema_scope(&run_id, &target, &schema))
}

#[tauri::command]
pub async fn database_schema_apply(
    state: State<'_, AppState>,
    run_id: String,
    approval_id: String,
) -> Result<DatabaseValidationRow, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let migration = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration not found".to_string())?;
    let target_id = migration
        .target_endpoint_id
        .ok_or_else(|| "save and select a PostgreSQL target endpoint first".to_string())?;
    let target = state
        .db
        .database_endpoint_get(&target_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "target endpoint not found".to_string())?;
    if target.role != "target" || target.engine != "postgres" {
        return Err("the migration target must be a role=target PostgreSQL endpoint".into());
    }
    let path = schema_path(&state, &run_id);
    let schema = std::fs::read_to_string(&path)
        .map_err(|error| format!("generate artifacts first: {error}"))?;
    let scope = schema_scope(&run_id, &target, &schema);
    require_approval(&state.db, &approval_id, &scope).await?;
    let password = read_secret(&target.id)
        .ok_or_else(|| "the target database password is not available".to_string())?;
    let check = CommandSpec::new("psql")
        .args([
            "-X",
            "-q",
            "-A",
            "-t",
            "-h",
            &target.host,
            "-p",
            &target.port.to_string(),
            "-U",
            &target.username,
            "-d",
            &target.database_name,
            "-c",
            "SELECT count(*) FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema')",
        ])
        .timeout(60)
        .env("PGPASSWORD", &password)
        .env("PGSSLMODE", &target.ssl_mode);
    let check = process::run_bounded(&check, 16 * 1024)
        .await
        .map_err(fail)?;
    if !check.success {
        return Err(format!(
            "target preflight failed: {}",
            check.combined().trim()
        ));
    }
    let objects = check.stdout.trim().parse::<i64>().unwrap_or(-1);
    if objects != 0 {
        return Err(format!(
            "the target database already contains {objects} object(s); use an isolated empty database"
        ));
    }
    let spec = CommandSpec::new("psql")
        .args([
            "-X",
            "-q",
            "-v",
            "ON_ERROR_STOP=1",
            "-h",
            &target.host,
            "-p",
            &target.port.to_string(),
            "-U",
            &target.username,
            "-d",
            &target.database_name,
            "-f",
            &path.to_string_lossy(),
        ])
        .timeout(900)
        .env("PGPASSWORD", password)
        .env("PGSSLMODE", &target.ssl_mode);
    let output = process::run_bounded(&spec, MAX_PERSISTED_OUTPUT)
        .await
        .map_err(fail)?;
    let detail = bounded_output(&output.combined());
    let state_name = if output.success { "passed" } else { "failed" };
    let validation = state
        .db
        .database_validation_insert(
            &migration.id,
            None,
            1,
            "schema_apply",
            state_name,
            Some(&sha256_bytes(schema.as_bytes())),
            None,
            Some(&detail),
        )
        .await
        .map_err(fail)?;
    if output.success {
        state
            .db
            .database_migration_set_state(&migration.id, "schema_applied")
            .await
            .map_err(fail)?;
        state
            .db
            .audit_record(
                "user",
                "database.schema.apply",
                Some(run_id.as_str()),
                Some(&sha256_bytes(scope.as_bytes())),
                "schema applied",
            )
            .await
            .map_err(fail)?;
    } else {
        state
            .db
            .database_migration_set_state(&migration.id, "schema_failed")
            .await
            .map_err(fail)?;
        return Err(format!("psql failed: {detail}"));
    }
    Ok(validation)
}

fn worktree_scope(run_id: &str, branch: &str, worktree: &str) -> String {
    serde_json::json!({
        "kind": "database_worktree_prepare",
        "run": run_id,
        "branch": branch,
        "worktree": worktree,
    })
    .to_string()
}

#[tauri::command]
pub async fn database_worktree_scope(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    if run.kind != "db_migration" {
        return Err("this is not a database migration run".into());
    }
    let worktree = state.paths.runs_dir.join(&run_id).join("db-worktree");
    let branch = format!(
        "forge/db-postgres-{}",
        run_id.chars().take(8).collect::<String>()
    );
    Ok(worktree_scope(
        &run_id,
        &branch,
        &worktree.to_string_lossy(),
    ))
}

#[tauri::command]
pub async fn database_worktree_prepare(
    state: State<'_, AppState>,
    run_id: String,
    approval_id: String,
) -> Result<DatabaseWorktreeView, String> {
    if !safe_segment(&run_id) {
        return Err("invalid run id".into());
    }
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    if run.worktree_path.is_some() {
        return Err("this database run already has a worktree".into());
    }
    let project = state
        .db
        .project_get(&run.project_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "project not found".to_string())?;
    if !project.is_git {
        return Err("database worktrees require a Git repository".into());
    }
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let bundle = build_artifacts(&analysis);
    let worktree = state.paths.runs_dir.join(&run_id).join("db-worktree");
    let branch = format!(
        "forge/db-postgres-{}",
        run_id.chars().take(8).collect::<String>()
    );
    let scope = worktree_scope(&run_id, &branch, &worktree.to_string_lossy());
    require_approval(&state.db, &approval_id, &scope).await?;
    let git = Git::new();
    git.create_worktree_or_resume(Path::new(&project.resolved_path), &worktree, &branch)
        .await
        .map_err(fail)?;

    let files = [
        ("database/postgresql/schema.sql", bundle.schema_sql.as_str()),
        (
            "database/postgresql/0001_01_01_000000_create_postgresql_baseline.php",
            bundle.baseline_migration.as_str(),
        ),
        (
            "database/postgresql/report.md",
            bundle.report_markdown.as_str(),
        ),
        (
            ".env.postgresql.example",
            "APP_ENV=local\nDB_CONNECTION=pgsql\nDB_HOST=127.0.0.1\nDB_PORT=5432\nDB_DATABASE=\nDB_USERNAME=\nDB_PASSWORD=\nDB_SSLMODE=prefer\n",
        ),
    ];
    let mut written = Vec::new();
    for (relative, contents) in files {
        let destination = worktree.join(relative);
        atomic_write(&destination, contents.as_bytes()).map_err(fail)?;
        written.push(destination.to_string_lossy().to_string());
    }
    let changes = serde_json::to_vec_pretty(&bundle.code_changes).map_err(fail)?;
    let changes_path = worktree.join("database/postgresql/code-changes.json");
    atomic_write(&changes_path, &changes).map_err(fail)?;
    written.push(changes_path.to_string_lossy().to_string());

    let worktree_text = worktree.to_string_lossy().to_string();
    state
        .db
        .run_set_paths(&run_id, Some(worktree_text.as_str()), None)
        .await
        .map_err(fail)?;
    if let Some(migration) = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?
    {
        state
            .db
            .database_migration_set_state(&migration.id, "worktree_ready")
            .await
            .map_err(fail)?;
    }
    state
        .db
        .audit_record(
            "user",
            "database.worktree.prepare",
            Some(run_id.as_str()),
            None,
            &format!("{branch}: {} files", written.len()),
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseWorktreeView {
        worktree: worktree_text,
        branch,
        files: written,
    })
}

fn data_scope(
    run_id: &str,
    source: &DatabaseEndpointRow,
    target: &DatabaseEndpointRow,
    tables: &[String],
) -> String {
    serde_json::json!({
        "kind": "database_data_copy",
        "run": run_id,
        "source": source.id,
        "target": target.id,
        "tables": tables,
    })
    .to_string()
}

#[tauri::command]
pub async fn database_manual_objects_list(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Vec<DatabaseManualObjectRow>, String> {
    let migration = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration not found".to_string())?;
    state
        .db
        .database_manual_objects_list(&migration.id)
        .await
        .map_err(fail)
}

#[tauri::command]
pub async fn database_manual_object_save(
    state: State<'_, AppState>,
    run_id: String,
    object_type: String,
    object_name: String,
    target_sql: String,
) -> Result<DatabaseManualObjectRow, String> {
    if !matches!(
        object_type.as_str(),
        "view" | "trigger" | "routine" | "event"
    ) {
        return Err("object_type must be view, trigger, routine or event".into());
    }
    if object_name.trim().is_empty() || target_sql.trim().is_empty() {
        return Err("object name and SQL are required".into());
    }
    let migration = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration not found".to_string())?;
    state
        .db
        .database_manual_object_save(&migration.id, &object_type, object_name.trim(), &target_sql)
        .await
        .map_err(fail)
}

fn manual_scope(run_id: &str, object: &DatabaseManualObjectRow) -> String {
    serde_json::json!({
        "kind": "database_manual_object_apply",
        "run": run_id,
        "object": object.id,
        "object_type": object.object_type,
        "object_name": object.object_name,
        "sql_sha256": sha256_bytes(object.target_sql.as_bytes()),
    })
    .to_string()
}

#[tauri::command]
pub async fn database_manual_object_scope(
    state: State<'_, AppState>,
    run_id: String,
    object_id: String,
) -> Result<String, String> {
    let object = state
        .db
        .database_manual_object_get(&object_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "manual object not found".to_string())?;
    Ok(manual_scope(&run_id, &object))
}

#[tauri::command]
pub async fn database_manual_object_apply(
    state: State<'_, AppState>,
    run_id: String,
    object_id: String,
    approval_id: String,
) -> Result<DatabaseManualObjectRow, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let (_, target, migration) = data_endpoints(&state, &run).await?;
    let object = state
        .db
        .database_manual_object_get(&object_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "manual object not found".to_string())?;
    if object.migration_id != migration.id {
        return Err("manual object does not belong to this migration".into());
    }
    let scope = manual_scope(&run_id, &object);
    require_approval(&state.db, &approval_id, &scope).await?;
    let password = read_secret(&target.id)
        .ok_or_else(|| "the target database password is not available".to_string())?;
    let safe_name = safe_file_stem(&object.object_name);
    let folder = state
        .paths
        .runs_dir
        .join(&run_id)
        .join("database")
        .join("manual");
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let path = folder.join(format!("{}-{safe_name}.sql", object.object_type));
    atomic_write(&path, object.target_sql.as_bytes()).map_err(fail)?;
    let spec = CommandSpec::new("psql")
        .args([
            "-X",
            "-q",
            "-1",
            "-v",
            "ON_ERROR_STOP=1",
            "-h",
            &target.host,
            "-p",
            &target.port.to_string(),
            "-U",
            &target.username,
            "-d",
            &target.database_name,
            "-f",
            &path.to_string_lossy(),
        ])
        .timeout(900)
        .env("PGPASSWORD", password)
        .env("PGSSLMODE", &target.ssl_mode);
    let output = process::run_bounded(&spec, MAX_PERSISTED_OUTPUT)
        .await
        .map_err(fail)?;
    let validation = bounded_output(&output.combined());
    state
        .db
        .database_manual_object_set_state(
            &object.id,
            if output.success { "applied" } else { "failed" },
            &validation,
        )
        .await
        .map_err(fail)?;
    state
        .db
        .database_validation_insert(
            &migration.id,
            Some(&object.object_name),
            1,
            "manual_object",
            if output.success { "passed" } else { "failed" },
            None,
            None,
            Some(&validation),
        )
        .await
        .map_err(fail)?;
    if !output.success {
        return Err(format!(
            "manual {} {} failed: {}",
            object.object_type, object.object_name, validation
        ));
    }

    if let Some(analysis_run) = state
        .db
        .run_list(Some(&run.project_id))
        .await
        .map_err(fail)?
        .into_iter()
        .find(|candidate| candidate.kind == "db_analysis")
    {
        let rule = format!("{}-manual", object.object_type);
        for finding in state
            .db
            .database_findings_list(&analysis_run.id)
            .await
            .map_err(fail)?
        {
            if finding.rule_id == rule
                && finding.object_name.as_deref() == Some(&object.object_name)
            {
                state
                    .db
                    .database_finding_decide(
                        &finding.id,
                        "fixed",
                        Some("manual PostgreSQL translation applied"),
                    )
                    .await
                    .map_err(fail)?;
            }
        }
    }
    state
        .db
        .audit_record(
            "user",
            "database.manual_object.apply",
            Some(run_id.as_str()),
            Some(&sha256_bytes(scope.as_bytes())),
            &format!("{} {}", object.object_type, object.object_name),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .database_manual_object_get(&object.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "manual object disappeared".to_string())
}

async fn psql_rows(
    target: &DatabaseEndpointRow,
    password: &str,
    query: &str,
) -> Result<Vec<Vec<String>>, String> {
    let spec = CommandSpec::new("psql")
        .args([
            "-X",
            "-q",
            "-A",
            "-t",
            "-F",
            "\t",
            "-h",
            &target.host,
            "-p",
            &target.port.to_string(),
            "-U",
            &target.username,
            "-d",
            &target.database_name,
            "-c",
            query,
        ])
        .timeout(120)
        .env("PGPASSWORD", password)
        .env("PGSSLMODE", &target.ssl_mode);
    let output = process::run_bounded(&spec, 1024 * 1024)
        .await
        .map_err(fail)?;
    if !output.success {
        return Err(format!(
            "schema catalog query failed: {}",
            bounded_output(&output.combined())
        ));
    }
    Ok(output
        .stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.split('\t').map(ToString::to_string).collect())
        .collect())
}

fn type_params(target_type: &str) -> Vec<i64> {
    let Some(start) = target_type.find('(') else {
        return Vec::new();
    };
    let Some(end) = target_type[start..].find(')') else {
        return Vec::new();
    };
    target_type[start + 1..start + end]
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

fn indexdef_method(definition: &str) -> String {
    let lower = definition.to_ascii_lowercase();
    let Some(position) = lower.find(" using ") else {
        return String::new();
    };
    lower[position + 7..]
        .trim_start()
        .split(['(', ' '])
        .next()
        .unwrap_or("")
        .to_string()
}

fn indexdef_unique(definition: &str) -> bool {
    definition
        .trim()
        .to_ascii_lowercase()
        .starts_with("create unique index")
}

fn parse_quoted_ident(text: &str) -> String {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('"') {
        let mut name = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(character) = chars.next() {
            if character == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    name.push('"');
                    continue;
                }
                break;
            }
            name.push(character);
        }
        name
    } else {
        text.split_whitespace().next().unwrap_or("").to_string()
    }
}

fn indexdef_columns(definition: &str) -> Vec<(String, Option<i64>)> {
    let Some(start) = definition.find('(') else {
        return Vec::new();
    };
    let bytes = definition.as_bytes();
    let mut depth = 0i32;
    let mut end = None;
    for (index, byte) in bytes.iter().enumerate().skip(start) {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(end) = end else {
        return Vec::new();
    };
    let inner = &definition[start + 1..end];
    let mut terms = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    let mut in_single = false;
    let mut chars = inner.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\'' if !in_single => {
                in_single = true;
                current.push(character);
            }
            '\'' if in_single => {
                current.push(character);
                if chars.peek() == Some(&'\'') {
                    current.push(chars.next().unwrap());
                } else {
                    in_single = false;
                }
            }
            '(' if !in_single => {
                depth += 1;
                current.push(character);
            }
            ')' if !in_single => {
                depth -= 1;
                current.push(character);
            }
            ',' if !in_single && depth == 0 => {
                terms.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        terms.push(current.trim().to_string());
    }
    terms
        .iter()
        .filter(|term| !term.is_empty())
        .map(|term| {
            let lower = term.to_ascii_lowercase();
            if lower.starts_with("left(") {
                let inside = &term[term.find('(').unwrap_or(0) + 1..];
                let mut parts = inside.rsplitn(2, ')');
                let _ = parts.next();
                let args = parts.next().unwrap_or(inside);
                let mut split = args.splitn(2, ',');
                let column = parse_quoted_ident(split.next().unwrap_or(""));
                let prefix = split
                    .next()
                    .and_then(|value| value.trim().parse::<i64>().ok());
                (column, prefix)
            } else {
                (parse_quoted_ident(term), None)
            }
        })
        .collect()
}

fn expected_pg_type(target_type: &str) -> String {
    let lower = target_type.to_ascii_lowercase();
    let base = lower.split(['(', ' ']).next().unwrap_or("");
    match base {
        "varchar" => "character varying".to_string(),
        "char" => "character".to_string(),
        "timestamptz" => "timestamp with time zone".to_string(),
        "timestamp" => "timestamp without time zone".to_string(),
        "time" => "time without time zone".to_string(),
        "timetz" => "time with time zone".to_string(),
        "double" => "double precision".to_string(),
        other => other.to_string(),
    }
}

#[tauri::command]
pub async fn database_schema_verify(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<DatabaseSchemaReport, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let (_, target, migration) = data_endpoints(&state, &run).await?;
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let password = read_secret(&target.id)
        .ok_or_else(|| "the target database password is not available".to_string())?;
    #[derive(Debug, Clone)]
    struct ActualColumn {
        data_type: String,
        nullable: bool,
        char_len: Option<i64>,
        precision: Option<i64>,
        scale: Option<i64>,
        dt_precision: Option<i64>,
        identity: bool,
        udt_name: String,
    }
    let parse_opt = |value: &str| value.trim().parse::<i64>().ok();
    let column_rows = psql_rows(
        &target,
        &password,
        "SELECT c.table_name, c.column_name, c.data_type, c.is_nullable, COALESCE(c.character_maximum_length::text,''), COALESCE(c.numeric_precision::text,''), COALESCE(c.numeric_scale::text,''), COALESCE(c.datetime_precision::text,''), c.is_identity, c.udt_name FROM information_schema.columns c JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name WHERE c.table_schema = 'public' AND t.table_type = 'BASE TABLE' ORDER BY c.table_name, c.ordinal_position",
    )
    .await?;
    let mut actual = std::collections::BTreeMap::<String, Vec<(String, ActualColumn)>>::new();
    for fields in &column_rows {
        if fields.len() != 10 {
            continue;
        }
        actual.entry(fields[0].clone()).or_default().push((
            fields[1].clone(),
            ActualColumn {
                data_type: fields[2].clone(),
                nullable: fields[3].eq_ignore_ascii_case("YES"),
                char_len: parse_opt(&fields[4]),
                precision: parse_opt(&fields[5]),
                scale: parse_opt(&fields[6]),
                dt_precision: parse_opt(&fields[7]),
                identity: fields[8].eq_ignore_ascii_case("YES"),
                udt_name: fields[9].clone(),
            },
        ));
    }
    let mut actual_pk = std::collections::BTreeMap::<String, Vec<String>>::new();
    for fields in psql_rows(
        &target,
        &password,
        "SELECT tc.table_name, kcu.column_name FROM information_schema.table_constraints tc JOIN information_schema.key_column_usage kcu ON kcu.constraint_schema = tc.constraint_schema AND kcu.constraint_name = tc.constraint_name AND kcu.table_schema = tc.table_schema WHERE tc.constraint_type = 'PRIMARY KEY' AND tc.table_schema = 'public' ORDER BY tc.table_name, kcu.ordinal_position",
    )
    .await?
    {
        if fields.len() == 2 {
            actual_pk
                .entry(fields[0].clone())
                .or_default()
                .push(fields[1].clone());
        }
    }
    let mut actual_indexes = std::collections::BTreeMap::<String, Vec<(String, String)>>::new();
    for fields in psql_rows(
        &target,
        &password,
        "SELECT tablename, indexname, indexdef FROM pg_indexes WHERE schemaname = 'public' ORDER BY tablename, indexname",
    )
    .await?
    {
        if fields.len() == 3 {
            actual_indexes
                .entry(fields[0].clone())
                .or_default()
                .push((fields[1].clone(), fields[2].clone()));
        }
    }
    let mut actual_fks = std::collections::BTreeMap::<
        (String, String),
        (Vec<String>, String, Vec<String>, String, String),
    >::new();
    for fields in psql_rows(
        &target,
        &password,
        "SELECT tc.table_name, tc.constraint_name, kcu.column_name, ccu.table_name, ccu.column_name, rc.delete_rule, rc.update_rule FROM information_schema.table_constraints tc JOIN information_schema.key_column_usage kcu ON kcu.constraint_schema = tc.constraint_schema AND kcu.constraint_name = tc.constraint_name AND kcu.table_schema = tc.table_schema JOIN information_schema.constraint_column_usage ccu ON ccu.constraint_schema = tc.constraint_schema AND ccu.constraint_name = tc.constraint_name AND ccu.ordinal_position = kcu.ordinal_position JOIN information_schema.referential_constraints rc ON rc.constraint_schema = tc.constraint_schema AND rc.constraint_name = tc.constraint_name WHERE tc.constraint_type = 'FOREIGN KEY' AND tc.table_schema = 'public' ORDER BY tc.table_name, tc.constraint_name, kcu.ordinal_position",
    )
    .await?
    {
        if fields.len() != 7 {
            continue;
        }
        let entry = actual_fks
            .entry((fields[0].clone(), fields[1].clone()))
            .or_insert_with(|| {
                (
                    Vec::new(),
                    fields[3].clone(),
                    Vec::new(),
                    fields[5].clone(),
                    fields[6].clone(),
                )
            });
        entry.0.push(fields[2].clone());
        entry.2.push(fields[4].clone());
    }

    let mut problems = Vec::new();
    let mut expected_columns = 0usize;
    for object in analysis
        .objects
        .iter()
        .filter(|object| object.object_type == "table")
    {
        let Some(columns) = actual.get(&object.target_name) else {
            problems.push(format!("missing table {}", object.target_name));
            continue;
        };
        for (name, _) in columns {
            if !object.columns.iter().any(|column| &column.name == name) {
                problems.push(format!("unexpected column {}.{}", object.target_name, name));
            }
        }
        for column in &object.columns {
            expected_columns += 1;
            let Some((_, actual_column)) = columns.iter().find(|(name, _)| name == &column.name)
            else {
                problems.push(format!(
                    "missing column {}.{}",
                    object.target_name, column.name
                ));
                continue;
            };
            let expected = expected_pg_type(&column.target_type);
            let type_ok = if column.target_type.contains("[]") {
                let element = column.target_type.replace("[]", "");
                let udt = match expected_pg_type(&element).as_str() {
                    "text" => "_text",
                    "integer" => "_int4",
                    "bigint" => "_int8",
                    "smallint" => "_int2",
                    "boolean" => "_bool",
                    "numeric" => "_numeric",
                    "real" => "_float4",
                    "double precision" => "_float8",
                    "timestamp with time zone" => "_timestamptz",
                    "timestamp without time zone" => "_timestamp",
                    "date" => "_date",
                    "uuid" => "_uuid",
                    "jsonb" => "_jsonb",
                    "bytea" => "_bytea",
                    _ => "",
                };
                actual_column.data_type.eq_ignore_ascii_case("ARRAY")
                    && actual_column.udt_name == udt
            } else {
                actual_column.data_type == expected
            };
            if !type_ok {
                problems.push(format!(
                    "type mismatch {}.{}: expected {expected}, got {} ({})",
                    object.target_name,
                    column.name,
                    actual_column.data_type,
                    actual_column.udt_name
                ));
            }
            if actual_column.nullable != column.nullable {
                problems.push(format!(
                    "nullability mismatch {}.{}",
                    object.target_name, column.name
                ));
            }
            let params = type_params(&column.target_type);
            let lower = column.target_type.to_ascii_lowercase();
            let base = lower.split(['(', ' ']).next().unwrap_or("");
            match base {
                "varchar" | "char" => {
                    if !params.is_empty() && actual_column.char_len != Some(params[0]) {
                        problems.push(format!(
                            "length mismatch {}.{}",
                            object.target_name, column.name
                        ));
                    }
                }
                "numeric" | "decimal" => {
                    if params.len() >= 2
                        && (actual_column.precision != Some(params[0])
                            || actual_column.scale != Some(params[1]))
                    {
                        problems.push(format!(
                            "precision mismatch {}.{}",
                            object.target_name, column.name
                        ));
                    }
                }
                "timestamp" | "timestamptz" | "time" | "timetz"
                    if !params.is_empty() && actual_column.dt_precision != Some(params[0]) =>
                {
                    problems.push(format!(
                        "datetime precision mismatch {}.{}",
                        object.target_name, column.name
                    ));
                }
                "timestamp" | "timestamptz" | "time" | "timetz" => {}
                _ => {}
            }
            if column.target_type.contains("GENERATED") && !actual_column.identity {
                problems.push(format!(
                    "identity mismatch {}.{}",
                    object.target_name, column.name
                ));
            }
        }
        let expected_pk = object.primary_key.clone();
        let found_pk = actual_pk
            .get(&object.target_name)
            .cloned()
            .unwrap_or_default();
        if found_pk != expected_pk {
            problems.push(format!(
                "primary key mismatch {}: expected {:?}, got {:?}",
                object.target_name, expected_pk, found_pk
            ));
        }
        for index in &object.indexes {
            if index.method.eq_ignore_ascii_case("gin") {
                continue;
            }
            let expected_name = target_index_name(&object.target_name, &index.name);
            let definition = actual_indexes.get(&object.target_name).and_then(|indexes| {
                indexes
                    .iter()
                    .find(|(name, _)| name == &expected_name)
                    .map(|(_, def)| def.clone())
            });
            let Some(definition) = definition else {
                problems.push(format!(
                    "missing index {expected_name} on {}",
                    object.target_name
                ));
                continue;
            };
            let method_ok = indexdef_method(&definition) == index.method.to_ascii_lowercase();
            let unique_ok = indexdef_unique(&definition) == index.unique;
            let expected_columns = index
                .columns
                .iter()
                .map(|column| (column.name.clone(), column.prefix_length))
                .collect::<Vec<_>>();
            let columns_ok = indexdef_columns(&definition) == expected_columns;
            if !method_ok || !unique_ok || !columns_ok {
                problems.push(format!(
                    "index definition mismatch {expected_name} on {}: {definition}",
                    object.target_name
                ));
            }
        }
        for foreign in &object.foreign_keys {
            let key = (object.target_name.clone(), foreign.name.clone());
            match actual_fks.get(&key) {
                None => problems.push(format!(
                    "missing foreign key {} on {}",
                    foreign.name, object.target_name
                )),
                Some((cols, ref_table, ref_cols, on_delete, on_update)) => {
                    if *cols != foreign.columns
                        || ref_table != &foreign.referenced_table
                        || *ref_cols != foreign.referenced_columns
                        || !on_delete.eq_ignore_ascii_case(&foreign.on_delete)
                        || !on_update.eq_ignore_ascii_case(&foreign.on_update)
                    {
                        problems.push(format!(
                            "foreign key mismatch {} on {}",
                            foreign.name, object.target_name
                        ));
                    }
                }
            }
        }
    }
    for (table, name) in actual_fks.keys() {
        let known = analysis.objects.iter().any(|object| {
            object.object_type == "table"
                && object.target_name == *table
                && object
                    .foreign_keys
                    .iter()
                    .any(|foreign| &foreign.name == name)
        });
        if !known {
            problems.push(format!("unexpected foreign key {name} on {table}"));
        }
    }
    for table in actual.keys() {
        if !analysis
            .objects
            .iter()
            .any(|object| object.object_type == "table" && &object.target_name == table)
        {
            problems.push(format!("unexpected table {table}"));
        }
    }
    let passed = problems.is_empty();
    let detail = if passed {
        "PostgreSQL catalog matches expected tables, columns, types, PKs, indexes and FKs."
            .to_string()
    } else {
        problems.join("; ")
    };
    state
        .db
        .database_validation_insert(
            &migration.id,
            None,
            2,
            "schema_diff",
            if passed { "passed" } else { "failed" },
            Some(&format!("{} tables", analysis.objects.len())),
            Some(&format!("{} tables", actual.len())),
            Some(&detail),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .database_migration_set_state(
            &migration.id,
            if passed {
                "schema_verified"
            } else {
                "schema_mismatch"
            },
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseSchemaReport {
        tables: actual.len(),
        columns: expected_columns,
        passed,
        detail,
    })
}

fn pk_sequential_safe(table: &DataCopyTable) -> bool {
    !table.primary_key.is_empty()
        && table.primary_key.iter().all(|pk| {
            table
                .columns
                .iter()
                .find(|column| &column.name == pk)
                .is_some_and(|column| {
                    let target = column.target_type.to_ascii_lowercase();
                    [
                        "bigint",
                        "integer",
                        "smallint",
                        "numeric",
                        "uuid",
                        "date",
                        "timestamp",
                        "timestamptz",
                    ]
                    .iter()
                    .any(|prefix| target.starts_with(prefix))
                })
        })
}

fn hash_scope(
    run_id: &str,
    source: &DatabaseEndpointRow,
    target: &DatabaseEndpointRow,
    tables: &[String],
) -> String {
    serde_json::json!({
        "kind": "database_verify_data",
        "run": run_id,
        "source": source.id,
        "target": target.id,
        "tables": tables,
    })
    .to_string()
}

#[tauri::command]
pub async fn database_hash_scope(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    let (source, target, _) = data_endpoints(&state, &run).await?;
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let tables = copy_tables(&analysis)
        .into_iter()
        .map(|table| table.name)
        .collect::<Vec<_>>();
    if tables.is_empty() {
        return Err("there are no tables to verify".into());
    }
    Ok(hash_scope(&run_id, &source, &target, &tables))
}

#[tauri::command]
pub async fn database_verify_data(
    state: State<'_, AppState>,
    run_id: String,
    approval_id: String,
) -> Result<DatabaseDataHashReport, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let (source, target, migration) = data_endpoints(&state, &run).await?;
    if !matches!(
        migration.state.as_str(),
        "data_copied" | "verified" | "tests_passed"
    ) {
        return Err("copy the data before verifying canonical hashes".into());
    }
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let tables = copy_tables(&analysis);
    let names = tables
        .iter()
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let scope = hash_scope(&run_id, &source, &target, &names);
    require_approval(&state.db, &approval_id, &scope).await?;
    let source_password = read_secret(&source.id)
        .ok_or_else(|| "the source database password is not available".to_string())?;
    let target_password = read_secret(&target.id)
        .ok_or_else(|| "the target database password is not available".to_string())?;

    for table in &tables {
        let source_query = source_json_query(table);
        let source_spec = CommandSpec::new("mysql")
            .args([
                "--connect-timeout=8",
                "--batch",
                "--raw",
                "--skip-column-names",
                "--default-character-set=utf8mb4",
                "-h",
                &source.host,
                "-P",
                &source.port.to_string(),
                "-u",
                &source.username,
                "-D",
                &source.database_name,
                "-e",
                &source_query,
            ])
            .timeout(3_600)
            .env("MYSQL_PWD", &source_password);
        let mut source_sink = HashSink::new(if pk_sequential_safe(table) {
            CanonicalHasher::sequential()
        } else {
            CanonicalHasher::new()
        });
        let source_output = process::run_streaming_chunks(
            &source_spec,
            MAX_PERSISTED_OUTPUT,
            |chunk, is_stderr| {
                source_sink.feed(chunk, is_stderr);
            },
        )
        .await
        .map_err(fail)?;
        source_sink.finish();
        let source_error = source_sink.error.clone();
        if !source_output.success || source_error.is_some() {
            let detail = bounded_output(&format!(
                "{}{}",
                source_error.as_deref().unwrap_or(""),
                source_output.combined()
            ));
            state
                .db
                .database_migration_set_state(&migration.id, "verification_failed")
                .await
                .map_err(fail)?;
            state
                .db
                .database_validation_insert(
                    &migration.id,
                    Some(&table.name),
                    3,
                    "data_hash",
                    "failed",
                    None,
                    None,
                    Some(&detail),
                )
                .await
                .map_err(fail)?;
            return Err(format!(
                "reading canonical source rows for {} failed: {}",
                table.name, detail
            ));
        }
        let source_hash =
            std::mem::replace(&mut source_sink.hasher, CanonicalHasher::new()).finalize();
        let target_query = target_json_query(table);
        let target_spec = CommandSpec::new("psql")
            .args([
                "-X",
                "-q",
                "-A",
                "-t",
                "-h",
                &target.host,
                "-p",
                &target.port.to_string(),
                "-U",
                &target.username,
                "-d",
                &target.database_name,
                "-c",
                &target_query,
            ])
            .timeout(3_600)
            .env("PGPASSWORD", &target_password)
            .env("PGSSLMODE", &target.ssl_mode);
        let mut target_sink = HashSink::new(if pk_sequential_safe(table) {
            CanonicalHasher::sequential()
        } else {
            CanonicalHasher::new()
        });
        let target_output = process::run_streaming_chunks(
            &target_spec,
            MAX_PERSISTED_OUTPUT,
            |chunk, is_stderr| {
                target_sink.feed(chunk, is_stderr);
            },
        )
        .await
        .map_err(fail)?;
        target_sink.finish();
        let target_error = target_sink.error.clone();
        if !target_output.success || target_error.is_some() {
            let detail = bounded_output(&format!(
                "{}{}",
                target_error.as_deref().unwrap_or(""),
                target_output.combined()
            ));
            state
                .db
                .database_migration_set_state(&migration.id, "verification_failed")
                .await
                .map_err(fail)?;
            state
                .db
                .database_validation_insert(
                    &migration.id,
                    Some(&table.name),
                    3,
                    "data_hash",
                    "failed",
                    Some(&source_hash.0),
                    None,
                    Some(&detail),
                )
                .await
                .map_err(fail)?;
            return Err(format!(
                "reading canonical target rows for {} failed: {}",
                table.name, detail
            ));
        }
        let target_hash =
            std::mem::replace(&mut target_sink.hasher, CanonicalHasher::new()).finalize();
        let passed = source_hash == target_hash;
        state
            .db
            .database_validation_insert(
                &migration.id,
                Some(&table.name),
                3,
                "data_hash",
                if passed { "passed" } else { "failed" },
                Some(&source_hash.0),
                Some(&target_hash.0),
                Some(&format!(
                    "{} source rows, {} target rows",
                    source_hash.1, target_hash.1
                )),
            )
            .await
            .map_err(fail)?;
        if !passed {
            state
                .db
                .database_migration_set_state(&migration.id, "verification_failed")
                .await
                .map_err(fail)?;
            return Err(format!(
                "canonical data hash mismatch for table {} (source {} rows, target {} rows)",
                table.name, source_hash.1, target_hash.1
            ));
        }
    }
    state
        .db
        .database_migration_set_state(&migration.id, "verified")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.verify_data",
            Some(run_id.as_str()),
            Some(&sha256_bytes(scope.as_bytes())),
            &format!("{} tables hashed", tables.len()),
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseDataHashReport {
        tables: tables.len(),
        state: "verified".into(),
        detail: "Canonical JSON row hashes match for every table.".into(),
    })
}

async fn data_endpoints(
    state: &AppState,
    run: &RunRow,
) -> Result<
    (
        DatabaseEndpointRow,
        DatabaseEndpointRow,
        DatabaseMigrationRow,
    ),
    String,
> {
    let migration = state
        .db
        .database_migration_for_run(&run.id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration not found".to_string())?;
    let source_id = migration
        .source_endpoint_id
        .as_deref()
        .ok_or_else(|| "database migration has no source endpoint".to_string())?;
    let target_id = migration
        .target_endpoint_id
        .as_deref()
        .ok_or_else(|| "database migration has no target endpoint".to_string())?;
    let source = state
        .db
        .database_endpoint_get(source_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "source endpoint not found".to_string())?;
    let target = state
        .db
        .database_endpoint_get(target_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "target endpoint not found".to_string())?;
    if source.role != "source" || source.engine != "mysql" {
        return Err("data copy needs a source MySQL endpoint".into());
    }
    if target.role != "target" || target.engine != "postgres" {
        return Err("data copy needs a target PostgreSQL endpoint".into());
    }
    Ok((source, target, migration))
}

#[tauri::command]
pub async fn database_data_scope(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    let (source, target, _) = data_endpoints(&state, &run).await?;
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let tables = copy_tables(&analysis)
        .into_iter()
        .map(|table| table.name)
        .collect::<Vec<_>>();
    if tables.is_empty() {
        return Err("there are no tables to copy".into());
    }
    Ok(data_scope(&run_id, &source, &target, &tables))
}

#[tauri::command]
pub async fn database_data_copy(
    state: State<'_, AppState>,
    run_id: String,
    approval_id: String,
) -> Result<DatabaseDataCopyReport, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let (source, target, migration) = data_endpoints(&state, &run).await?;
    if !matches!(
        migration.state.as_str(),
        "schema_applied" | "schema_verified" | "data_copied" | "data_failed"
    ) {
        return Err("apply the generated schema to the isolated target first".into());
    }
    let (_, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    let tables = copy_tables(&analysis);
    if tables.is_empty() {
        return Err("there are no tables to copy".into());
    }
    if analysis
        .objects
        .iter()
        .any(|object| object.status == "blocked")
    {
        return Err(
            "the analysis still has blocked tables; resolve them before copying data".into(),
        );
    }
    let scope = data_scope(
        &run_id,
        &source,
        &target,
        &tables
            .iter()
            .map(|table| table.name.clone())
            .collect::<Vec<_>>(),
    );
    require_approval(&state.db, &approval_id, &scope).await?;

    if !safe_segment(&run_id) {
        return Err("invalid run id".into());
    }
    let source_password = read_secret(&source.id)
        .ok_or_else(|| "the source database password is not available".to_string())?;
    let target_password = read_secret(&target.id)
        .ok_or_else(|| "the target database password is not available".to_string())?;
    let data_dir = state
        .paths
        .runs_dir
        .join(&run_id)
        .join("database")
        .join("data");
    std::fs::create_dir_all(&data_dir).map_err(fail)?;

    let copy_paths = tables
        .iter()
        .map(|table| data_dir.join(format!("{}.copy", safe_file_stem(&table.name))))
        .collect::<Vec<_>>();
    let mut snapshot_script =
        String::from("SET time_zone = '+00:00'; START TRANSACTION WITH CONSISTENT SNAPSHOT; ");
    for (index, table) in tables.iter().enumerate() {
        snapshot_script.push_str(&format!(
            "SELECT 'HIPPO_SECTION', '{index}', '{}'; {};",
            table.name.replace('\'', "''"),
            mysql_select_body(table)
        ));
    }
    snapshot_script.push_str(" COMMIT;");
    let snapshot = CommandSpec::new("mysql")
        .args([
            "--connect-timeout=8",
            "--batch",
            "--raw",
            "--skip-column-names",
            "--default-character-set=utf8mb4",
            "-h",
            &source.host,
            "-P",
            &source.port.to_string(),
            "-u",
            &source.username,
            "-D",
            &source.database_name,
            "-e",
            &snapshot_script,
        ])
        .timeout(3_600)
        .env("MYSQL_PWD", &source_password);
    let mut sink = SnapshotSink {
        tables: &tables,
        data_dir: &data_dir,
        current: None,
        writer: None,
        rows: vec![0i64; tables.len()],
        error: None,
        pending: Vec::new(),
    };
    let output =
        process::run_streaming_chunks(&snapshot, MAX_PERSISTED_OUTPUT, |chunk, is_stderr| {
            sink.feed(chunk, is_stderr);
        })
        .await
        .map_err(fail)?;
    sink.finish();
    let current = sink.current;
    let rows_by_table = sink.rows.clone();
    let stream_error = sink.error.clone();
    drop(sink.writer.take());
    if !output.success || stream_error.is_some() {
        for path in &copy_paths {
            let _ = std::fs::remove_file(path);
        }
        let failed_table = current
            .and_then(|index| tables.get(index))
            .or_else(|| tables.first());
        let detail = bounded_output(&format!(
            "{}{}",
            stream_error.as_deref().unwrap_or(""),
            output.combined()
        ));
        state
            .db
            .database_migration_set_state(&migration.id, "data_failed")
            .await
            .map_err(fail)?;
        if let Some(table) = failed_table {
            let _ = state
                .db
                .database_validation_insert(
                    &migration.id,
                    Some(&table.name),
                    3,
                    "data_copy",
                    "failed",
                    None,
                    None,
                    Some(&detail),
                )
                .await;
        }
        return Err(format!("reading snapshot from MySQL failed: {detail}"));
    }

    // Truncate every target table in one statement so existing FKs do not
    // block the emptying, then load parents before children (topological).
    let truncate_path = data_dir.join("truncate-all.psql");
    atomic_write(&truncate_path, truncate_all_script(&tables).as_bytes()).map_err(fail)?;
    let truncate_spec = CommandSpec::new("psql")
        .args([
            "-X",
            "-q",
            "-v",
            "ON_ERROR_STOP=1",
            "-h",
            &target.host,
            "-p",
            &target.port.to_string(),
            "-U",
            &target.username,
            "-d",
            &target.database_name,
            "-f",
            &truncate_path.to_string_lossy(),
        ])
        .timeout(300)
        .env("PGPASSWORD", &target_password)
        .env("PGSSLMODE", &target.ssl_mode);
    let truncate_output = process::run_bounded(&truncate_spec, MAX_PERSISTED_OUTPUT)
        .await
        .map_err(fail)?;
    let _ = std::fs::remove_file(&truncate_path);
    if !truncate_output.success {
        let detail = bounded_output(&truncate_output.combined());
        state
            .db
            .database_migration_set_state(&migration.id, "data_failed")
            .await
            .map_err(fail)?;
        return Err(format!("emptying target tables failed: {detail}"));
    }
    let mut load_order: Vec<usize> = Vec::new();
    let mut placed = std::collections::BTreeSet::<String>::new();
    let mut remaining: Vec<usize> = (0..tables.len()).collect();
    while !remaining.is_empty() {
        let mut progressed = false;
        remaining.retain(|&index| {
            let object = analysis
                .objects
                .iter()
                .find(|object| object.name == tables[index].name);
            let deps_ready = object.is_some_and(|object| {
                object
                    .foreign_keys
                    .iter()
                    .filter(|foreign| {
                        foreign.referenced_table != tables[index].name
                            && tables
                                .iter()
                                .any(|table| table.name == foreign.referenced_table)
                    })
                    .all(|foreign| placed.contains(&foreign.referenced_table))
            });
            if deps_ready {
                load_order.push(index);
                placed.insert(tables[index].name.clone());
                progressed = true;
                false
            } else {
                true
            }
        });
        if !progressed {
            load_order.append(&mut remaining);
            break;
        }
    }

    let mut copied_rows = 0i64;
    for &index in &load_order {
        let table = &tables[index];
        let rows = rows_by_table[index];
        let copy_path = &copy_paths[index];
        let script_path = data_dir.join(format!("{}.psql", safe_file_stem(&table.name)));
        let script = copy_script(table, copy_path).map_err(fail)?;
        atomic_write(&script_path, script.as_bytes()).map_err(fail)?;
        let psql = CommandSpec::new("psql")
            .args([
                "-X",
                "-q",
                "-v",
                "ON_ERROR_STOP=1",
                "-h",
                &target.host,
                "-p",
                &target.port.to_string(),
                "-U",
                &target.username,
                "-d",
                &target.database_name,
                "-f",
                &script_path.to_string_lossy(),
            ])
            .timeout(3_600)
            .env("PGPASSWORD", &target_password)
            .env("PGSSLMODE", &target.ssl_mode);
        let output = process::run_bounded(&psql, MAX_PERSISTED_OUTPUT)
            .await
            .map_err(fail)?;
        let _ = std::fs::remove_file(&script_path);
        if !output.success {
            let detail = bounded_output(&output.combined());
            let _ = std::fs::remove_file(copy_path);
            state
                .db
                .database_migration_set_state(&migration.id, "data_failed")
                .await
                .map_err(fail)?;
            state
                .db
                .database_validation_insert(
                    &migration.id,
                    Some(&table.name),
                    3,
                    "data_copy",
                    "failed",
                    Some(&rows.to_string()),
                    None,
                    Some(&detail),
                )
                .await
                .map_err(fail)?;
            return Err(format!(
                "copying table {} into PostgreSQL failed: {}",
                table.name, detail
            ));
        }
        let count = CommandSpec::new("psql")
            .args([
                "-X",
                "-q",
                "-A",
                "-t",
                "-h",
                &target.host,
                "-p",
                &target.port.to_string(),
                "-U",
                &target.username,
                "-d",
                &target.database_name,
                "-c",
                &format!(
                    "SELECT count(*) FROM \"{}\"",
                    table.name.replace('"', "\"\"")
                ),
            ])
            .timeout(120)
            .env("PGPASSWORD", &target_password)
            .env("PGSSLMODE", &target.ssl_mode);
        let count = process::run_bounded(&count, 64 * 1024)
            .await
            .map_err(fail)?;
        let target_rows = count.stdout.trim().parse::<i64>().unwrap_or(-1);
        let passed = target_rows == rows;
        state
            .db
            .database_validation_insert(
                &migration.id,
                Some(&table.name),
                3,
                "data_copy",
                if passed { "passed" } else { "failed" },
                Some(&rows.to_string()),
                Some(&target_rows.to_string()),
                None,
            )
            .await
            .map_err(fail)?;
        if !passed {
            state
                .db
                .database_migration_set_state(&migration.id, "data_failed")
                .await
                .map_err(fail)?;
            return Err(format!(
                "table {} copied {rows} source rows but PostgreSQL reports {target_rows}",
                table.name
            ));
        }
        if table.primary_key.len() == 1 {
            let pk_column = &table.primary_key[0];
            let table_literal = format!("\"{}\"", table.name.replace('"', "\"\""));
            let pk_ident = format!("\"{}\"", pk_column.replace('"', "\"\""));
            let pk_literal = pk_column.replace('\'', "''");
            let sequence = CommandSpec::new("psql")
                .args([
                    "-X",
                    "-q",
                    "-A",
                    "-t",
                    "-h",
                    &target.host,
                    "-p",
                    &target.port.to_string(),
                    "-U",
                    &target.username,
                    "-d",
                    &target.database_name,
                    "-c",
                    &format!(
                        "SELECT setval(seq, max_id, max_id IS NOT NULL) FROM (SELECT pg_get_serial_sequence('{}', '{}') AS seq, MAX({}) AS max_id FROM {}) s WHERE seq IS NOT NULL",
                        table_literal.replace('\'', "''"),
                        pk_literal,
                        pk_ident,
                        table_literal
                    ),
                ])
                .timeout(120)
                .env("PGPASSWORD", &target_password)
                .env("PGSSLMODE", &target.ssl_mode);
            let sequence = process::run_bounded(&sequence, MAX_PERSISTED_OUTPUT)
                .await
                .map_err(fail)?;
            if !sequence.success {
                state
                    .db
                    .database_migration_set_state(&migration.id, "data_failed")
                    .await
                    .map_err(fail)?;
                return Err(format!(
                    "table {} copied but its identity sequence could not be synchronized: {}",
                    table.name,
                    bounded_output(&sequence.combined())
                ));
            }
        }
        copied_rows += rows;
        let _ = std::fs::remove_file(copy_path);
    }
    state
        .db
        .database_migration_set_state(&migration.id, "data_copied")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.data.copy",
            Some(run_id.as_str()),
            Some(&sha256_bytes(scope.as_bytes())),
            &format!("{} tables, {copied_rows} rows", tables.len()),
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseDataCopyReport {
        tables: tables.len(),
        rows: copied_rows,
        state: "data_copied".into(),
        detail: "Row counts matched after canonical copy.".into(),
    })
}

fn app_test_scope(run_id: &str, target: &DatabaseEndpointRow, worktree: &str) -> String {
    serde_json::json!({
        "kind": "database_app_tests",
        "run": run_id,
        "target": target.id,
        "worktree": worktree,
        "command": "php artisan test --no-interaction",
    })
    .to_string()
}

#[tauri::command]
pub async fn database_app_test_scope(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<String, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    let worktree = run
        .worktree_path
        .as_deref()
        .ok_or_else(|| "prepare the database worktree first".to_string())?;
    let (_, target, _) = data_endpoints(&state, &run).await?;
    Ok(app_test_scope(&run_id, &target, worktree))
}

#[tauri::command]
pub async fn database_app_tests(
    state: State<'_, AppState>,
    run_id: String,
    approval_id: String,
) -> Result<DatabaseValidationRow, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let worktree = PathBuf::from(
        run.worktree_path
            .clone()
            .ok_or_else(|| "prepare the database worktree first".to_string())?,
    );
    let (_, target, migration) = data_endpoints(&state, &run).await?;
    if !worktree.join("artisan").exists() {
        return Err("the worktree is not a Laravel project with artisan".into());
    }
    if !worktree.join("vendor/autoload.php").exists() {
        return Err("run composer install in the database worktree first".into());
    }
    let scope = app_test_scope(&run_id, &target, &worktree.to_string_lossy());
    require_approval(&state.db, &approval_id, &scope).await?;
    let password = read_secret(&target.id)
        .ok_or_else(|| "the target database password is not available".to_string())?;
    let spec = CommandSpec::new("php")
        .args(["artisan", "test", "--no-interaction"])
        .cwd(&worktree)
        .timeout(3_600)
        .env("APP_ENV", "testing")
        .env("DB_CONNECTION", "pgsql")
        .env("DB_HOST", &target.host)
        .env("DB_PORT", target.port.to_string())
        .env("DB_DATABASE", &target.database_name)
        .env("DB_USERNAME", &target.username)
        .env("DB_PASSWORD", password)
        .env("DB_SSLMODE", &target.ssl_mode)
        .env("CACHE_STORE", "array")
        .env("SESSION_DRIVER", "array")
        .env("QUEUE_CONNECTION", "sync")
        .env("MAIL_MAILER", "array");
    let output = process::run_bounded(&spec, MAX_PERSISTED_OUTPUT)
        .await
        .map_err(fail)?;
    let detail = bounded_output(&output.combined());
    let state_name = if output.success { "passed" } else { "failed" };
    let validation = state
        .db
        .database_validation_insert(
            &migration.id,
            None,
            4,
            "app_tests",
            state_name,
            None,
            None,
            Some(&detail),
        )
        .await
        .map_err(fail)?;
    if !output.success {
        state
            .db
            .database_migration_set_state(&migration.id, "tests_failed")
            .await
            .map_err(fail)?;
        return Err(format!("PHP tests failed: {detail}"));
    }
    state
        .db
        .database_migration_set_state(&migration.id, "tests_passed")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.app_tests",
            Some(run_id.as_str()),
            Some(&sha256_bytes(scope.as_bytes())),
            "passed",
        )
        .await
        .map_err(fail)?;
    Ok(validation)
}

fn cutover_runbook(
    run: &RunRow,
    migration: &DatabaseMigrationRow,
    source: &DatabaseEndpointRow,
    target: &DatabaseEndpointRow,
) -> String {
    format!(
        "# Database cutover runbook\n\n\
         - Project run: `{run_id}`\n\
         - Source: `{source_db}` at `{source_host}` (MySQL)\n\
         - Target: `{target_db}` at `{target_host}` (PostgreSQL {target_version})\n\
         - Source fingerprint: `{fingerprint}`\n\n\
         ## Preflight\n\n\
         1. Keep the source read-only; stop workers, cron and queue consumers.\n\
         2. Take and verify a MySQL backup before freezing writes.\n\
         3. Confirm the target has no application connections and enough disk.\n\
         4. Re-run data row-count and application tests if the source changed.\n\n\
         ## Switch\n\n\
         1. Put the application in maintenance mode and confirm no writes remain.\n\
         2. Update the secret manager/environment: `DB_CONNECTION=pgsql`, `DB_HOST={target_host}`,\n\
            `DB_PORT={target_port}`, `DB_DATABASE={target_db}`, `DB_USERNAME={target_user}`,\n\
            `DB_SSLMODE={target_ssl}`; keep the password in the secret manager only.\n\
         3. Run `php artisan config:clear`, restart PHP/Octane and queue workers.\n\
         4. Run health checks and a read/write smoke test.\n\
         5. Leave maintenance mode only after sign-off.\n\n\
         ## Rollback\n\n\
         1. Put the application back into maintenance mode.\n\
         2. Restore `DB_CONNECTION=mysql` and the original MySQL settings.\n\
         3. Run `php artisan config:clear` and restart the workers.\n\
         4. Verify health and writes. Do not delete MySQL.\n\
         5. Once writes begin on PostgreSQL, rollback needs reverse reconciliation; record the point of no return.\n\n\
         ## Evidence\n\n\
         Attach the passed data-copy and PHP test validations to the release record. Any blocker or unapproved deviation stops the cutover.\n",
        run_id = run.id,
        source_db = source.database_name,
        source_host = source.host,
        target_db = target.database_name,
        target_host = target.host,
        target_version = migration.target_version,
        target_port = target.port,
        target_user = target.username,
        target_ssl = target.ssl_mode,
        fingerprint = migration.source_fingerprint,
    )
}

#[tauri::command]
pub async fn database_cutover_prepare(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<DatabaseCutoverView, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let (source, target, migration) = data_endpoints(&state, &run).await?;
    let validations = state
        .db
        .database_validations_list(&migration.id)
        .await
        .map_err(fail)?;
    let (analysis_run, analysis) = latest_database_analysis(&state, &run.project_id).await?;
    if analysis.source_fingerprint != migration.source_fingerprint {
        return Err(
            "the source fingerprint changed since the plan; rerun analysis, plan and validation"
                .into(),
        );
    }
    let unresolved = state
        .db
        .database_findings_list(&analysis_run.id)
        .await
        .map_err(fail)?
        .into_iter()
        .filter(|finding| {
            (finding.severity == "blocker"
                || (finding.severity == "high"
                    && matches!(
                        finding.rule_id.as_str(),
                        "generated-column" | "fulltext" | "spatial" | "enum" | "set"
                    )))
                && !matches!(
                    finding.decision.as_str(),
                    "accepted" | "fixed" | "deviation"
                )
        })
        .count();
    if unresolved > 0 {
        return Err(format!(
            "the database plan has {unresolved} unresolved blocker(s); fix or explicitly accept each deviation first"
        ));
    }
    let mut latest = std::collections::BTreeMap::<(String, String), (String, String)>::new();
    for validation in &validations {
        let key = (
            validation.kind.clone(),
            validation.object_name.clone().unwrap_or_default(),
        );
        // Validations arrive ordered by (created_at, id); the last write wins,
        // which is the most recent insertion even within the same second.
        latest.insert(
            key,
            (validation.created_at.clone(), validation.state.clone()),
        );
    }
    let passed = |kind: &str, object: &str| {
        latest
            .get(&(kind.to_string(), object.to_string()))
            .is_some_and(|(_, state)| state == "passed")
    };
    let table_names = analysis
        .objects
        .iter()
        .filter(|object| object.object_type == "table")
        .map(|object| object.name.clone())
        .collect::<Vec<_>>();
    let data_passed =
        !table_names.is_empty() && table_names.iter().all(|table| passed("data_copy", table));
    let hash_passed =
        !table_names.is_empty() && table_names.iter().all(|table| passed("data_hash", table));
    let tests_passed = passed("app_tests", "");
    let replay_passed = passed("http_replay", "");
    let schema_passed = passed("schema_diff", "");
    if !data_passed {
        return Err(
            "the latest data-copy validation must pass for every table before cutover".into(),
        );
    }
    if !hash_passed {
        return Err(
            "the latest canonical data hash must pass for every table before cutover".into(),
        );
    }
    if !tests_passed {
        return Err("run and pass the PHP application tests before cutover".into());
    }
    if !schema_passed {
        return Err("run the PostgreSQL schema diff before cutover".into());
    }
    if !replay_passed {
        return Err("run and pass the HTTP replay before cutover".into());
    }
    let runbook = cutover_runbook(&run, &migration, &source, &target);
    let path = state
        .paths
        .runs_dir
        .join(&run_id)
        .join("database")
        .join("cutover-runbook.md");
    atomic_write(&path, runbook.as_bytes()).map_err(fail)?;
    let evidence = serde_json::json!({
        "data_copy": true,
        "app_tests": true,
        "target_version": migration.target_version,
        "source_fingerprint": migration.source_fingerprint,
    })
    .to_string();
    let cutover = state
        .db
        .database_cutover_create(&migration.id, "ready", &evidence)
        .await
        .map_err(fail)?;
    state
        .db
        .database_migration_set_state(&migration.id, "cutover_ready")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.cutover.prepare",
            Some(run_id.as_str()),
            None,
            "cutover ready",
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseCutoverView {
        state: cutover.state,
        checks: vec![
            "plan approved".into(),
            "schema applied".into(),
            "data copy row counts passed".into(),
            "canonical data hashes passed".into(),
            "schema diff passed".into(),
            "PHP application tests passed".into(),
            "HTTP replay passed".into(),
            "runbook generated".into(),
        ],
        runbook,
        file: path.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub async fn database_cutover_rollback(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<DatabaseCutoverView, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    let (_, _, migration) = data_endpoints(&state, &run).await?;
    let existing = state
        .db
        .database_cutover_latest(&migration.id)
        .await
        .map_err(fail)?;
    let evidence = existing
        .as_ref()
        .map(|row| row.evidence_json.clone())
        .unwrap_or_else(|| "{}".into());
    let cutover = match existing {
        Some(row) => {
            state
                .db
                .database_cutover_set_state(&row.id, "rolled_back", &evidence)
                .await
                .map_err(fail)?;
            DatabaseCutoverRow {
                state: "rolled_back".into(),
                ..row
            }
        }
        None => state
            .db
            .database_cutover_create(&migration.id, "rolled_back", &evidence)
            .await
            .map_err(fail)?,
    };
    state
        .db
        .database_migration_set_state(&migration.id, "rolled_back")
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.cutover.rollback",
            Some(run_id.as_str()),
            None,
            "rolled back to MySQL",
        )
        .await
        .map_err(fail)?;
    Ok(DatabaseCutoverView {
        state: cutover.state,
        checks: vec!["rollback documented".into(), "MySQL remains intact".into()],
        runbook: "Restore DB_CONNECTION=mysql, clear config, restart workers and verify. Do not delete MySQL.".into(),
        file: state
            .paths
            .runs_dir
            .join(&run_id)
            .join("database")
            .join("cutover-runbook.md")
            .to_string_lossy()
            .to_string(),
    })
}

fn replay_scope(
    run_id: &str,
    mysql_base: &str,
    postgres_base: &str,
    scenarios_json: &str,
) -> Result<String, String> {
    let scenarios = replay_scenarios(scenarios_json)?;
    let mysql_base = replay_base(mysql_base)?;
    let postgres_base = replay_base(postgres_base)?;
    Ok(serde_json::json!({
        "kind": "database_replay",
        "run": run_id,
        "mysql_base": mysql_base,
        "postgres_base": postgres_base,
        "scenarios": scenarios,
    })
    .to_string())
}

#[tauri::command]
pub fn database_replay_scope(
    run_id: String,
    mysql_base: String,
    postgres_base: String,
    scenarios_json: String,
) -> Result<String, String> {
    replay_scope(&run_id, &mysql_base, &postgres_base, &scenarios_json)
}

#[tauri::command]
pub async fn database_replay_run(
    state: State<'_, AppState>,
    run_id: String,
    mysql_base: String,
    postgres_base: String,
    scenarios_json: String,
    approval_id: String,
) -> Result<ReplayReport, String> {
    let run = state
        .db
        .run_get(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database run not found".to_string())?;
    require_approved_database_plan(&state, &run).await?;
    let migration = state
        .db
        .database_migration_for_run(&run_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database migration not found".to_string())?;
    let scope = replay_scope(&run_id, &mysql_base, &postgres_base, &scenarios_json)?;
    require_approval(&state.db, &approval_id, &scope).await?;
    let scenarios = replay_scenarios(&scenarios_json)?;
    let mysql_base = replay_base(&mysql_base)?;
    let postgres_base = replay_base(&postgres_base)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(fail)?;
    let normalization = Normalization {
        volatile_keys: Vec::new(),
        accepted_paths: Vec::new(),
        ignore_body: false,
    };
    let mut cases = Vec::new();
    for scenario in &scenarios {
        let mysql = replay_response(&client, &mysql_base, scenario).await?;
        let postgres = replay_response(&client, &postgres_base, scenario).await?;
        cases.push(ReplayCase {
            name: scenario.name.clone(),
            method: scenario.method.clone(),
            path: scenario.path.clone(),
            php_status: mysql.status,
            rust_status: postgres.status,
            comparison: compare(&mysql, &postgres, &normalization),
        });
    }
    let passed_cases = cases
        .iter()
        .filter(|case| case.comparison.verdict != ValidationVerdict::Mismatch)
        .count();
    let passed = passed_cases == cases.len();
    let summary = format!("{passed_cases} of {} replay scenarios matched", cases.len());
    let report = ReplayReport {
        passed,
        total: cases.len(),
        passed_cases,
        cases,
        summary: summary.clone(),
    };
    state
        .db
        .database_validation_insert(
            &migration.id,
            None,
            7,
            "http_replay",
            if passed { "passed" } else { "failed" },
            None,
            None,
            Some(&summary),
        )
        .await
        .map_err(fail)?;
    state
        .db
        .database_migration_set_state(
            &migration.id,
            if passed {
                "replay_passed"
            } else {
                "replay_failed"
            },
        )
        .await
        .map_err(fail)?;
    state
        .db
        .audit_record(
            "user",
            "database.replay",
            Some(run_id.as_str()),
            Some(&sha256_bytes(scope.as_bytes())),
            &summary,
        )
        .await
        .map_err(fail)?;
    Ok(report)
}

#[tauri::command]
pub fn database_profiles() -> Result<Vec<TargetDatabaseProfile>, String> {
    TargetDatabaseProfile::available().map_err(fail)
}
