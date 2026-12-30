use forge_core::ids::new_id;
use forge_local::databases::{self, ENGINES};
use forge_platform::{CommandSpec, process};
use forge_storage::models::DatabaseInstanceRow;
use serde::Serialize;
use tauri::State;

use crate::{
    commands::helpers::{delete_secret, fail, read_secret, store_secret},
    state::AppState,
};

#[derive(Debug, Serialize)]
pub struct DatabaseEngineInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub default_version: &'static str,
    pub internal_port: u16,
}

#[tauri::command]
pub fn database_engines() -> Vec<DatabaseEngineInfo> {
    ENGINES
        .iter()
        .map(|engine| DatabaseEngineInfo {
            id: engine.id,
            label: engine.label,
            default_version: engine.default_version,
            internal_port: engine.internal_port,
        })
        .collect()
}

#[tauri::command]
pub async fn database_versions(engine: String) -> Result<Vec<String>, String> {
    databases::versions(&engine).await.map_err(fail)
}

#[tauri::command]
pub async fn database_instances(
    state: State<'_, AppState>,
) -> Result<Vec<DatabaseInstanceRow>, String> {
    let rows = state.db.database_instance_list().await.map_err(fail)?;
    let mut result = Vec::new();
    for mut row in rows {
        match databases::state(&row.container_name).await {
            Ok(current) if current != row.state => {
                state
                    .db
                    .database_instance_set_state(&row.id, &current)
                    .await
                    .map_err(fail)?;
                row.state = current;
            }
            Ok(_) => {}
            Err(_) => {
                if row.state != "missing" {
                    state
                        .db
                        .database_instance_set_state(&row.id, "missing")
                        .await
                        .map_err(fail)?;
                }
                row.state = "missing".into();
            }
        }
        result.push(row);
    }
    Ok(result)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn database_create(
    state: State<'_, AppState>,
    engine: String,
    version: String,
    port: u16,
    database_name: String,
    username: String,
    password: Option<String>,
) -> Result<DatabaseInstanceRow, String> {
    let def = databases::engine(&engine).map_err(fail)?;
    if port < 1024 {
        return Err("choose a port above 1023".into());
    }
    if !forge_local::ports::is_free(port).await {
        return Err(format!("port {port} is already in use"));
    }
    let database_name = database_name.trim();
    if database_name.is_empty()
        || !database_name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return Err("database name must use letters, digits or underscore".into());
    }
    let username = username.trim();
    if username.is_empty()
        || !username
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return Err("username must use letters, digits or underscore".into());
    }
    let password = password
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| hex::encode(rand::random::<[u8; 12]>()));
    if password.len() < 8 {
        return Err("password must have at least 8 characters".into());
    }
    let version = version.trim();
    if version.is_empty() {
        return Err("choose a version".into());
    }

    let id = new_id();
    let container_name = format!(
        "hipposhift-{}-{}",
        def.id,
        id.chars().rev().take(6).collect::<String>().to_lowercase()
    );
    let volume = format!("hipposhift-db-{id}");
    store_secret(&id, &password)?;
    if let Err(error) = databases::create(
        &engine,
        version,
        &container_name,
        port,
        database_name,
        username,
        &password,
        &volume,
    )
    .await
    {
        delete_secret(&id);
        return Err(fail(error));
    }
    match state
        .db
        .database_instance_create(
            &id,
            &engine,
            version,
            &container_name,
            port as i64,
            database_name,
            username,
            &volume,
            "running",
        )
        .await
    {
        Ok(row) => Ok(row),
        Err(error) => {
            let _ = databases::remove(&container_name).await;
            delete_secret(&id);
            Err(fail(error))
        }
    }
}

async fn instance(state: &AppState, id: &str) -> Result<DatabaseInstanceRow, String> {
    state
        .db
        .database_instance_get(id)
        .await
        .map_err(fail)?
        .ok_or_else(|| "database instance not found".to_string())
}

#[tauri::command]
pub async fn database_action(
    state: State<'_, AppState>,
    id: String,
    action: String,
) -> Result<DatabaseInstanceRow, String> {
    let row = instance(&state, &id).await?;
    match action.as_str() {
        "start" => databases::start(&row.container_name).await.map_err(fail)?,
        "stop" => databases::stop(&row.container_name).await.map_err(fail)?,
        other => return Err(format!("unknown action: {other}")),
    }
    let current = databases::state(&row.container_name)
        .await
        .unwrap_or_else(|_| "unknown".into());
    state
        .db
        .database_instance_set_state(&id, &current)
        .await
        .map_err(fail)?;
    instance(&state, &id).await
}

#[tauri::command]
pub async fn database_logs(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let row = instance(&state, &id).await?;
    databases::logs(&row.container_name).await.map_err(fail)
}

#[tauri::command]
pub async fn database_credential(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let _ = instance(&state, &id).await?;
    read_secret(&id).ok_or_else(|| "the database password is not available".to_string())
}

#[tauri::command]
pub async fn database_delete(
    state: State<'_, AppState>,
    id: String,
    drop_data: bool,
) -> Result<(), String> {
    let row = instance(&state, &id).await?;
    databases::remove(&row.container_name).await.map_err(fail)?;
    state.db.database_instance_delete(&id).await.map_err(fail)?;
    delete_secret(&id);
    if drop_data {
        let _ = databases::remove_volume(&row.data_path).await;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct DatabaseBackupInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub created_at: String,
}

async fn docker_exec(
    row: &DatabaseInstanceRow,
    env: Option<(&str, String)>,
    args: &[&str],
) -> Result<String, String> {
    docker_exec_stdin(row, env, args, None).await
}

async fn docker_exec_stdin(
    row: &DatabaseInstanceRow,
    env: Option<(&str, String)>,
    args: &[&str],
    stdin_data: Option<Vec<u8>>,
) -> Result<String, String> {
    let mut argv = vec!["exec".to_string()];
    if let Some((key, value)) = env {
        argv.push("-e".into());
        argv.push(format!("{key}={value}"));
    }
    if stdin_data.is_some() {
        argv.push("-i".into());
    }
    argv.push(row.container_name.clone());
    argv.extend(args.iter().map(|value| value.to_string()));
    let mut spec = CommandSpec::new("docker").args(argv).timeout(300);
    if let Some(data) = stdin_data {
        spec = spec.stdin_bytes(data);
    }
    let output = process::run_bounded(&spec, 1024 * 1024)
        .await
        .map_err(fail)?;
    if !output.success {
        return Err(format!(
            "database command failed: {}",
            forge_core::redact::bounded_redacted(output.combined().trim(), 16_384)
        ));
    }
    Ok(output.stdout)
}

fn mongo_percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

async fn mongo_exec(
    row: &DatabaseInstanceRow,
    password: &str,
    script: &str,
) -> Result<String, String> {
    let uri = format!(
        "mongodb://{}:{}@127.0.0.1:27017/admin?authSource=admin",
        mongo_percent_encode(&row.username),
        mongo_percent_encode(password)
    );
    let uri_json = serde_json::to_string(&uri).map_err(fail)?;
    let full_script = format!("const __db = new Mongo({uri_json}).getDB('admin');\n{script}");
    // mongosh --file - does not read stdin, so stage the script as a temp
    // file (host + container) to keep credentials out of argv entirely.
    let local_script =
        std::env::temp_dir().join(format!("hippo-mongo-{}.js", forge_core::ids::new_id()));
    forge_platform::fsx::atomic_write(&local_script, full_script.as_bytes()).map_err(fail)?;
    let container_script = format!("/tmp/hippo-mongo-{}.js", forge_core::ids::new_id());
    let cp = CommandSpec::new("docker")
        .args([
            "cp",
            &local_script.to_string_lossy(),
            &format!("{}:{container_script}", row.container_name),
        ])
        .timeout(60);
    let cp_output = process::run_bounded(&cp, 16 * 1024).await.map_err(fail)?;
    let _ = std::fs::remove_file(&local_script);
    if !cp_output.success {
        return Err(format!(
            "staging mongo script failed: {}",
            forge_core::redact::bounded_redacted(cp_output.combined().trim(), 16_384)
        ));
    }
    let result = docker_exec(
        row,
        None,
        &["mongosh", "--quiet", "--file", &container_script],
    )
    .await;
    let _ = docker_exec(row, None, &["rm", "-f", &container_script]).await;
    result
}

fn valid_schema(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return Err("database name must use letters, digits or underscore".into());
    }
    Ok(name)
}

#[tauri::command]
pub async fn database_schemas(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<String>, String> {
    let row = instance(&state, &id).await?;
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    let output =
        match row.engine.as_str() {
            "postgres" => docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-Atc",
                    "SELECT datname FROM pg_database WHERE datistemplate = false ORDER BY datname",
                ],
            )
            .await?,
            "mysql" | "mariadb" => {
                docker_exec(
                    &row,
                    Some(("MYSQL_PWD", password)),
                    &["mysql", "-u", &row.username, "-N", "-e", "SHOW DATABASES"],
                )
                .await?
            }
            "mongo" => mongo_exec(
                &row,
                &password,
                "print(__db.adminCommand({listDatabases:1}).databases.map(d=>d.name).join('\\n'));",
            )
            .await?,
            "redis" | "valkey" => "db0".into(),
            _ => return Err("schema listing is not supported for this engine".into()),
        };
    Ok(output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect())
}

#[tauri::command]
pub async fn database_schema_create(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<(), String> {
    let name = valid_schema(&name)?;
    let row = instance(&state, &id).await?;
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    match row.engine.as_str() {
        "postgres" => {
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-c",
                    &format!("CREATE DATABASE \"{name}\""),
                ],
            )
            .await?;
        }
        "mysql" | "mariadb" => {
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &[
                    "mysql",
                    "-u",
                    &row.username,
                    "-e",
                    &format!("CREATE DATABASE `{name}`"),
                ],
            )
            .await?;
        }
        "mongo" => {
            let script = format!("__db.getSiblingDB('{name}').createCollection('_init');");
            mongo_exec(&row, &password, &script).await?;
        }
        "redis" | "valkey" => return Err("Redis and Valkey do not have named databases".into()),
        _ => return Err("schema creation is not supported for this engine".into()),
    }
    Ok(())
}

#[tauri::command]
pub async fn database_backup(
    state: State<'_, AppState>,
    id: String,
) -> Result<DatabaseBackupInfo, String> {
    let row = instance(&state, &id).await?;
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    let sql = match row.engine.as_str() {
        "postgres" => {
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "pg_dump",
                    "--create",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                ],
            )
            .await?
        }
        "mysql" | "mariadb" => {
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &[
                    "mysqldump",
                    "--databases",
                    "-u",
                    &row.username,
                    &row.database_name,
                ],
            )
            .await?
        }
        _ => return Err(
            "backup is implemented for PostgreSQL, MySQL and MariaDB; other engines are pending"
                .into(),
        ),
    };
    let folder = state.paths.data_dir.join("database-backups").join(&id);
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or_default();
    let path = folder.join(format!("{}-{stamp}.sql", row.engine));
    forge_platform::fsx::atomic_write(&path, sql.as_bytes()).map_err(fail)?;
    let mut entries = std::fs::read_dir(&folder)
        .map_err(fail)?
        .filter_map(|entry| entry.ok())
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.metadata().and_then(|meta| meta.modified()).ok());
    while entries.len() > 10 {
        if let Some(oldest) = entries.first() {
            let _ = std::fs::remove_file(oldest.path());
            entries.remove(0);
        }
    }
    Ok(backup_info(&path))
}

fn backup_info(path: &std::path::Path) -> DatabaseBackupInfo {
    let metadata = std::fs::metadata(path).ok();
    DatabaseBackupInfo {
        path: path.to_string_lossy().to_string(),
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default(),
        size: metadata.as_ref().map(|meta| meta.len()).unwrap_or_default(),
        created_at: metadata
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|value| value.as_secs().to_string())
            .unwrap_or_default(),
    }
}

#[tauri::command]
pub async fn database_backups(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<DatabaseBackupInfo>, String> {
    let _ = instance(&state, &id).await?;
    let folder = state.paths.data_dir.join("database-backups").join(&id);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut rows = std::fs::read_dir(folder)
        .map_err(fail)?
        .filter_map(|entry| entry.ok())
        .map(|entry| backup_info(&entry.path()))
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| right.name.cmp(&left.name));
    Ok(rows)
}

#[tauri::command]
pub async fn database_restore(
    state: State<'_, AppState>,
    id: String,
    path: String,
    recreate: bool,
) -> Result<String, String> {
    let row = instance(&state, &id).await?;
    if !matches!(row.engine.as_str(), "postgres" | "mysql" | "mariadb") {
        return Err("restore is implemented for PostgreSQL, MySQL and MariaDB".into());
    }
    let root = std::fs::canonicalize(state.paths.data_dir.join("database-backups").join(&id))
        .map_err(fail)?;
    let source = std::fs::canonicalize(&path).map_err(fail)?;
    if !source.starts_with(&root) || !source.is_file() {
        return Err("backup must be inside this database's backup folder".into());
    }
    let destination = "/tmp/hipposhift-restore.sql";
    let copy = process::run(
        &CommandSpec::new("docker")
            .args([
                "cp".to_string(),
                source.to_string_lossy().to_string(),
                format!("{}:{destination}", row.container_name),
            ])
            .timeout(300),
    )
    .await
    .map_err(fail)?;
    if !copy.success {
        return Err(format!(
            "copying the backup failed: {}",
            copy.combined().trim()
        ));
    }
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    let output = match row.engine.as_str() {
        "postgres" if recreate => {
            let drop = format!(
                "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
                row.database_name
            );
            docker_exec(
                &row,
                Some(("PGPASSWORD", password.clone())),
                &["psql", "-U", &row.username, "-d", "postgres", "-c", &drop],
            )
            .await?;
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    "postgres",
                    "-f",
                    destination,
                ],
            )
            .await?
        }
        "postgres" => {
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-f",
                    destination,
                ],
            )
            .await?
        }
        _ if recreate => {
            let drop = format!("DROP DATABASE IF EXISTS `{}`", row.database_name);
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password.clone())),
                &["mysql", "-u", &row.username, "-e", &drop],
            )
            .await?;
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &[
                    "mysql",
                    "-u",
                    &row.username,
                    "-e",
                    &format!("source {destination}"),
                ],
            )
            .await?
        }
        _ => {
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &[
                    "mysql",
                    "-u",
                    &row.username,
                    &row.database_name,
                    "-e",
                    &format!("source {destination}"),
                ],
            )
            .await?
        }
    };
    let _ = docker_exec(&row, None, &["rm", "-f", destination]).await;
    Ok(output)
}

#[tauri::command]
pub async fn database_users(state: State<'_, AppState>, id: String) -> Result<Vec<String>, String> {
    let row = instance(&state, &id).await?;
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    let output = match row.engine.as_str() {
        "postgres" => {
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-Atc",
                    "SELECT rolname FROM pg_roles WHERE rolcanlogin ORDER BY rolname",
                ],
            )
            .await?
        }
        "mysql" | "mariadb" => {
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &[
                    "mysql",
                    "-u",
                    &row.username,
                    "-N",
                    "-e",
                    "SELECT user FROM mysql.user WHERE user NOT LIKE 'mysql.%' ORDER BY user",
                ],
            )
            .await?
        }
        "mongo" => {
            mongo_exec(
                &row,
                &password,
                "__db.getSiblingDB('admin').getUsers().users.forEach(u=>print(u.user));",
            )
            .await?
        }
        _ => return Err("user listing is not supported for this engine".into()),
    };
    let mut users = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    users.sort();
    users.dedup();
    Ok(users)
}

#[tauri::command]
pub async fn database_user_create(
    state: State<'_, AppState>,
    id: String,
    username: String,
    password: String,
) -> Result<(), String> {
    let username = valid_schema(&username)?;
    if password.len() < 8 {
        return Err("password must have at least 8 characters".into());
    }
    let row = instance(&state, &id).await?;
    let root = read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    let escaped = password.replace('\'', "''");
    match row.engine.as_str() {
        "postgres" => {
            let sql = format!(
                "CREATE ROLE \"{username}\" LOGIN PASSWORD '{escaped}'; GRANT ALL PRIVILEGES ON DATABASE \"{}\" TO \"{username}\";",
                row.database_name
            );
            docker_exec(
                &row,
                Some(("PGPASSWORD", root)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-c",
                    &sql,
                ],
            )
            .await?;
        }
        "mysql" | "mariadb" => {
            let escaped = password.replace('\\', "\\\\").replace('\'', "\\'");
            let sql = format!(
                "CREATE USER '{username}'@'%' IDENTIFIED BY '{escaped}'; GRANT ALL PRIVILEGES ON `{}`.* TO '{username}'@'%'; FLUSH PRIVILEGES;",
                row.database_name
            );
            docker_exec(
                &row,
                Some(("MYSQL_PWD", root)),
                &["mysql", "-u", &row.username, "-e", &sql],
            )
            .await?;
        }
        "mongo" => {
            let db_json = serde_json::to_string(&row.database_name).map_err(fail)?;
            let user_json = serde_json::to_string(username).map_err(fail)?;
            let pwd_json = serde_json::to_string(&password).map_err(fail)?;
            let script = format!(
                "__db.getSiblingDB({db_json}).createUser({{user:{user_json}, pwd:{pwd_json}, roles:[{{role:'readWrite', db:{db_json}}}]}})"
            );
            mongo_exec(&row, &root, &script).await?;
        }
        _ => return Err("user creation is not supported for this engine".into()),
    }
    Ok(())
}

#[tauri::command]
pub async fn database_roles(state: State<'_, AppState>, id: String) -> Result<Vec<String>, String> {
    let row = instance(&state, &id).await?;
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    let output = match row.engine.as_str() {
        "postgres" => {
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-Atc",
                    "SELECT rolname FROM pg_roles ORDER BY rolname",
                ],
            )
            .await?
        }
        "mysql" | "mariadb" => {
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &[
                    "mysql",
                    "-u",
                    &row.username,
                    "-N",
                    "-e",
                    "SELECT User FROM mysql.user WHERE is_role = 'Y' ORDER BY User",
                ],
            )
            .await?
        }
        _ => return Err("role listing is not supported for this engine".into()),
    };
    let mut roles = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    roles.sort();
    roles.dedup();
    Ok(roles)
}

fn role_grant_scope(id: &str, username: &str, role: &str, grant: bool) -> String {
    serde_json::json!({
        "kind": "database_role_grant",
        "instance": id,
        "user": username,
        "role": role,
        "grant": grant,
    })
    .to_string()
}

#[tauri::command]
pub fn database_role_grant_scope(
    id: String,
    username: String,
    role: String,
    grant: bool,
) -> Result<String, String> {
    let username = valid_schema(&username)?;
    let role = valid_schema(&role)?;
    Ok(role_grant_scope(&id, username, role, grant))
}

#[tauri::command]
pub async fn database_role_grant(
    state: State<'_, AppState>,
    id: String,
    username: String,
    role: String,
    grant: bool,
    approval_id: String,
) -> Result<(), String> {
    let username = valid_schema(&username)?;
    let role = valid_schema(&role)?;
    let scope = role_grant_scope(&id, username, role, grant);
    crate::commands::helpers::require_approval(&state.db, &approval_id, &scope).await?;
    let row = instance(&state, &id).await?;
    let password =
        read_secret(&id).ok_or_else(|| "database password is not available".to_string())?;
    match row.engine.as_str() {
        "postgres" => {
            let verb = if grant { "GRANT" } else { "REVOKE" };
            let sql = format!("{verb} \"{role}\" TO \"{username}\";");
            docker_exec(
                &row,
                Some(("PGPASSWORD", password)),
                &[
                    "psql",
                    "-U",
                    &row.username,
                    "-d",
                    &row.database_name,
                    "-c",
                    &sql,
                ],
            )
            .await?;
        }
        "mysql" | "mariadb" => {
            let sql = if grant {
                format!("GRANT `{role}`@`%` TO `{username}`@`%`; FLUSH PRIVILEGES;")
            } else {
                format!("REVOKE `{role}`@`%` FROM `{username}`@`%`; FLUSH PRIVILEGES;")
            };
            docker_exec(
                &row,
                Some(("MYSQL_PWD", password)),
                &["mysql", "-u", &row.username, "-e", &sql],
            )
            .await?;
        }
        _ => return Err("role grants are not supported for this engine".into()),
    }
    state
        .db
        .audit_record(
            "user",
            "database.role_grant",
            Some(id.as_str()),
            Some(&crate::commands::helpers::scope_hash(&scope)),
            &format!(
                "{} {role} {} {username}",
                if grant { "grant" } else { "revoke" },
                if grant { "to" } else { "from" }
            ),
        )
        .await
        .map_err(fail)?;
    Ok(())
}
