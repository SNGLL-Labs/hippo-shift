use std::collections::BTreeMap;

use forge_core::{CoreError, Result};
use forge_platform::{CommandSpec, process};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceCatalog {
    pub server_version: String,
    pub sql_mode: String,
    pub lower_case_table_names: i64,
    pub character_set: String,
    pub collation: String,
    pub time_zone: String,
    pub tables: Vec<SourceTable>,
    #[serde(default)]
    pub views: Vec<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub routines: Vec<String>,
    #[serde(default)]
    pub events: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceTable {
    pub name: String,
    pub engine: String,
    pub collation: Option<String>,
    pub row_estimate: i64,
    pub data_bytes: i64,
    pub columns: Vec<SourceColumn>,
    pub primary_key: Vec<String>,
    #[serde(default)]
    pub indexes: Vec<SourceIndex>,
    #[serde(default)]
    pub foreign_keys: Vec<SourceForeignKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceIndex {
    pub name: String,
    pub unique: bool,
    pub index_type: String,
    pub columns: Vec<SourceIndexColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceIndexColumn {
    pub name: String,
    pub prefix_length: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceForeignKey {
    pub name: String,
    pub columns: Vec<String>,
    pub referenced_table: String,
    pub referenced_columns: Vec<String>,
    pub on_delete: String,
    pub on_update: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceColumn {
    pub name: String,
    pub column_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub extra: String,
    pub charset: Option<String>,
    pub collation: Option<String>,
    pub generation_expression: Option<String>,
}

pub struct MysqlConnection<'a> {
    pub host: &'a str,
    pub port: i64,
    pub database: &'a str,
    pub username: &'a str,
    pub password: &'a str,
}

async fn query(connection: &MysqlConnection<'_>, sql: &str) -> Result<String> {
    let port = connection.port.to_string();
    let spec = CommandSpec::new("mysql")
        .args([
            "--connect-timeout=8",
            "--batch",
            "--raw",
            "--skip-column-names",
            "--default-character-set=utf8mb4",
            "-h",
            connection.host,
            "-P",
            &port,
            "-u",
            connection.username,
            "-D",
            connection.database,
            "-e",
            sql,
        ])
        .timeout(120)
        .env("MYSQL_PWD", connection.password);
    let output = process::run(&spec).await?;
    if !output.success {
        return Err(CoreError::Other(format!(
            "MySQL catalog query failed: {}",
            output.combined().trim()
        )));
    }
    Ok(output.stdout)
}

fn json_lines(output: &str) -> Result<Vec<Value>> {
    output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str::<Value>(line)
                .map_err(|error| CoreError::Invalid(format!("catalog JSON: {error}")))
        })
        .collect()
}

pub async fn inspect(connection: &MysqlConnection<'_>) -> Result<SourceCatalog> {
    let server = query(
        connection,
        "SELECT JSON_OBJECT(
            'version', @@version,
            'sql_mode', @@sql_mode,
            'lower_case_table_names', @@lower_case_table_names,
            'character_set', @@character_set_server,
            'collation', @@collation_server,
            'time_zone', @@time_zone
        )",
    )
    .await?;
    let server = json_lines(&server)?
        .into_iter()
        .next()
        .ok_or_else(|| CoreError::Invalid("MySQL returned no server row".into()))?;
    let server_version = server
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    if !(server_version.starts_with("8.0.") || server_version.starts_with("8.4.")) {
        return Err(CoreError::Unsupported(format!(
            "MySQL {server_version} is not supported; use MySQL 8.0 or 8.4"
        )));
    }

    let tables_json = query(
        connection,
        "SELECT JSON_OBJECT(
            'name', table_name,
            'engine', engine,
            'collation', table_collation,
            'rows', table_rows,
            'bytes', COALESCE(data_length, 0) + COALESCE(index_length, 0)
        )
        FROM information_schema.tables
        WHERE table_schema = DATABASE() AND table_type = 'BASE TABLE'
        ORDER BY table_name",
    )
    .await?;
    let mut tables = BTreeMap::<String, SourceTable>::new();
    for row in json_lines(&tables_json)? {
        let Some(name) = row.get("name").and_then(Value::as_str) else {
            continue;
        };
        tables.insert(
            name.to_string(),
            SourceTable {
                name: name.to_string(),
                engine: row
                    .get("engine")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                collation: row
                    .get("collation")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                row_estimate: row.get("rows").and_then(Value::as_i64).unwrap_or(0),
                data_bytes: row.get("bytes").and_then(Value::as_i64).unwrap_or(0),
                columns: Vec::new(),
                primary_key: Vec::new(),
                indexes: Vec::new(),
                foreign_keys: Vec::new(),
            },
        );
    }

    let columns_json = query(
        connection,
        "SELECT JSON_OBJECT(
            'table', table_name,
            'name', column_name,
            'type', column_type,
            'nullable', is_nullable,
            'default', column_default,
            'extra', extra,
            'charset', character_set_name,
            'collation', collation_name,
            'generation', generation_expression
        )
        FROM information_schema.columns
        WHERE table_schema = DATABASE()
        ORDER BY table_name, ordinal_position",
    )
    .await?;
    for row in json_lines(&columns_json)? {
        let Some(table_name) = row.get("table").and_then(Value::as_str) else {
            continue;
        };
        let Some(table) = tables.get_mut(table_name) else {
            continue;
        };
        let Some(name) = row.get("name").and_then(Value::as_str) else {
            continue;
        };
        table.columns.push(SourceColumn {
            name: name.to_string(),
            column_type: row
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            nullable: row
                .get("nullable")
                .and_then(Value::as_str)
                .is_some_and(|value| value.eq_ignore_ascii_case("YES")),
            default: row
                .get("default")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            extra: row
                .get("extra")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            charset: row
                .get("charset")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            collation: row
                .get("collation")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            generation_expression: row
                .get("generation")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
        });
    }

    let keys_json = query(
        connection,
        "SELECT JSON_OBJECT('table', table_name, 'column', column_name)
         FROM information_schema.key_column_usage
         WHERE table_schema = DATABASE() AND constraint_name = 'PRIMARY'
         ORDER BY table_name, ordinal_position",
    )
    .await?;
    for row in json_lines(&keys_json)? {
        let Some(table_name) = row.get("table").and_then(Value::as_str) else {
            continue;
        };
        if let Some(table) = tables.get_mut(table_name)
            && let Some(column) = row.get("column").and_then(Value::as_str)
        {
            table.primary_key.push(column.to_string());
        }
    }

    let indexes_json = query(
        connection,
        "SELECT JSON_OBJECT(
            'table', table_name,
            'name', index_name,
            'unique', non_unique,
            'column', column_name,
            'seq', seq_in_index,
            'sub', sub_part,
            'type', index_type
        )
        FROM information_schema.statistics
        WHERE table_schema = DATABASE() AND index_name <> 'PRIMARY'
        ORDER BY table_name, index_name, seq_in_index",
    )
    .await?;
    let mut indexes = BTreeMap::<(String, String), SourceIndex>::new();
    for row in json_lines(&indexes_json)? {
        let (Some(table_name), Some(name)) = (
            row.get("table").and_then(Value::as_str),
            row.get("name").and_then(Value::as_str),
        ) else {
            continue;
        };
        let index = indexes
            .entry((table_name.to_string(), name.to_string()))
            .or_insert_with(|| SourceIndex {
                name: name.to_string(),
                unique: row.get("unique").and_then(Value::as_i64).unwrap_or(1) == 0,
                index_type: row
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("BTREE")
                    .to_string(),
                columns: Vec::new(),
            });
        if let Some(column) = row.get("column").and_then(Value::as_str) {
            index.columns.push(SourceIndexColumn {
                name: column.to_string(),
                prefix_length: row.get("sub").and_then(Value::as_i64),
            });
        }
    }
    for ((table_name, _), index) in indexes {
        if let Some(table) = tables.get_mut(&table_name) {
            table.indexes.push(index);
        }
    }

    let foreign_json = query(
        connection,
        "SELECT JSON_OBJECT(
            'table', k.table_name,
            'name', k.constraint_name,
            'column', k.column_name,
            'ref_table', k.referenced_table_name,
            'ref_column', k.referenced_column_name,
            'delete_rule', r.delete_rule,
            'update_rule', r.update_rule,
            'ordinal', k.ordinal_position
        )
        FROM information_schema.key_column_usage k
        JOIN information_schema.referential_constraints r
          ON r.constraint_schema = k.constraint_schema
         AND r.constraint_name = k.constraint_name
        WHERE k.table_schema = DATABASE() AND k.referenced_table_name IS NOT NULL
        ORDER BY k.table_name, k.constraint_name, k.ordinal_position",
    )
    .await?;
    let mut foreign_keys = BTreeMap::<(String, String), SourceForeignKey>::new();
    for row in json_lines(&foreign_json)? {
        let (Some(table_name), Some(name), Some(ref_table), Some(ref_column)) = (
            row.get("table").and_then(Value::as_str),
            row.get("name").and_then(Value::as_str),
            row.get("ref_table").and_then(Value::as_str),
            row.get("ref_column").and_then(Value::as_str),
        ) else {
            continue;
        };
        let foreign = foreign_keys
            .entry((table_name.to_string(), name.to_string()))
            .or_insert_with(|| SourceForeignKey {
                name: name.to_string(),
                columns: Vec::new(),
                referenced_table: ref_table.to_string(),
                referenced_columns: Vec::new(),
                on_delete: row
                    .get("delete_rule")
                    .and_then(Value::as_str)
                    .unwrap_or("NO ACTION")
                    .to_string(),
                on_update: row
                    .get("update_rule")
                    .and_then(Value::as_str)
                    .unwrap_or("NO ACTION")
                    .to_string(),
            });
        if let Some(column) = row.get("column").and_then(Value::as_str) {
            foreign.columns.push(column.to_string());
        }
        foreign.referenced_columns.push(ref_column.to_string());
    }
    for ((table_name, _), foreign) in foreign_keys {
        if let Some(table) = tables.get_mut(&table_name) {
            table.foreign_keys.push(foreign);
        }
    }

    async fn names(connection: &MysqlConnection<'_>, sql: &str) -> Result<Vec<String>> {
        let output = query(connection, sql).await?;
        Ok(json_lines(&output)?
            .into_iter()
            .filter_map(|row| {
                row.get("name")
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
            })
            .collect())
    }
    let views = names(
        connection,
        "SELECT JSON_OBJECT('name', table_name) AS value FROM information_schema.views WHERE table_schema = DATABASE()",
    )
    .await
    .unwrap_or_default();
    let triggers = names(
        connection,
        "SELECT JSON_OBJECT('name', trigger_name) AS value FROM information_schema.triggers WHERE trigger_schema = DATABASE()",
    )
    .await
    .unwrap_or_default();
    let routines = names(
        connection,
        "SELECT JSON_OBJECT('name', routine_name) AS value FROM information_schema.routines WHERE routine_schema = DATABASE()",
    )
    .await
    .unwrap_or_default();
    let events = names(
        connection,
        "SELECT JSON_OBJECT('name', event_name) AS value FROM information_schema.events WHERE event_schema = DATABASE()",
    )
    .await
    .unwrap_or_default();

    Ok(SourceCatalog {
        server_version,
        sql_mode: server
            .get("sql_mode")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        lower_case_table_names: server
            .get("lower_case_table_names")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        character_set: server
            .get("character_set")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        collation: server
            .get("collation")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        time_zone: server
            .get("time_zone")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        tables: tables.into_values().collect(),
        views,
        triggers,
        routines,
        events,
    })
}

impl SourceCatalog {
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let payload = serde_json::to_vec(self).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(payload);
        hex::encode(hasher.finalize())
    }
}
