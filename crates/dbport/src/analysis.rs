use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::LazyLock,
};

use forge_core::{Result, time::now_iso};
use forge_laravel::{
    ProjectAnalysis,
    extract::MigrationInfo,
    scanner::{read_text, walk_files},
};
use regex::Regex;
use sha2::{Digest, Sha256};

use crate::{
    ir::{
        AnalysisSummary, DatabaseAnalysis, DatabaseColumn, DatabaseFinding, DatabaseObject,
        PackageChange, stable_id,
    },
    profile::TargetDatabaseProfile,
};

static DB_CONNECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*DB_CONNECTION\s*=\s*([A-Za-z0-9_]+)").expect("env regex")
});

struct Rule {
    id: &'static str,
    severity: &'static str,
    title: &'static str,
    detail: &'static str,
    fix: &'static str,
    pattern: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        id: "raw-sql",
        severity: "high",
        title: "Raw SQL bypasses the query builder",
        detail: "Raw SQL must be reviewed and rewritten for PostgreSQL; MySQL functions, identifier quoting and null ordering can differ.",
        fix: "Translate the fragment and add a PostgreSQL integration test.",
        pattern: r"(?i)DB::(?:raw|select|statement|unprepared)\s*\(",
    },
    Rule {
        id: "raw-builder",
        severity: "high",
        title: "Raw query-builder clause",
        detail: "A raw select/where/having/order/group/join clause is not portable without review.",
        fix: "Replace with a PostgreSQL-compatible expression and cast booleans explicitly.",
        pattern: r"(?i)(?:where|select|having|orderBy|groupBy|from|join)Raw\s*\(",
    },
    Rule {
        id: "mysql-find-in-set",
        severity: "high",
        title: "FIND_IN_SET is MySQL-specific",
        detail: "FIND_IN_SET has no direct PostgreSQL function.",
        fix: "Use `value = ANY(string_to_array(column, ','))` or a normalized join table.",
        pattern: r"(?i)\bFIND_IN_SET\s*\(",
    },
    Rule {
        id: "mysql-group-concat",
        severity: "medium",
        title: "GROUP_CONCAT semantics differ",
        detail: "PostgreSQL uses string_agg and its ordering/null behavior differs.",
        fix: "Use string_agg with an explicit ORDER BY and test empty/null groups.",
        pattern: r"(?i)\bGROUP_CONCAT\s*\(",
    },
    Rule {
        id: "mysql-ifnull",
        severity: "low",
        title: "IFNULL is MySQL-specific",
        detail: "PostgreSQL uses COALESCE.",
        fix: "Replace IFNULL(a, b) with COALESCE(a, b).",
        pattern: r"(?i)\bIFNULL\s*\(",
    },
    Rule {
        id: "mysql-date-format",
        severity: "medium",
        title: "DATE_FORMAT/STR_TO_DATE syntax differs",
        detail: "PostgreSQL uses to_char/to_timestamp and different format tokens.",
        fix: "Rewrite the format string and cover the column with a data test.",
        pattern: r"(?i)\b(?:DATE_FORMAT|STR_TO_DATE)\s*\(",
    },
    Rule {
        id: "mysql-match",
        severity: "high",
        title: "MySQL MATCH ... AGAINST full-text search",
        detail: "PostgreSQL full-text search needs tsvector/tsquery or pg_trgm and an explicit language configuration.",
        fix: "Create a tsvector column/index and translate the query; verify ranking and stop words.",
        pattern: r"(?i)\bMATCH\s*\([^)]*\)\s*AGAINST\s*\(",
    },
    Rule {
        id: "mysql-upsert",
        severity: "high",
        title: "MySQL upsert/ignore syntax",
        detail: "ON DUPLICATE KEY and INSERT IGNORE rely on MySQL unique-index semantics.",
        fix: "Use ON CONFLICT with an explicit conflict target and verify the unique index.",
        pattern: r"(?i)\b(?:ON\s+DUPLICATE\s+KEY|INSERT\s+IGNORE|REPLACE\s+INTO)\b",
    },
    Rule {
        id: "mysql-lock",
        severity: "high",
        title: "MySQL named/advisory lock",
        detail: "GET_LOCK/RELEASE_LOCK are MySQL-specific.",
        fix: "Use PostgreSQL advisory locks or a database-backed lock.",
        pattern: r"(?i)\b(?:GET_LOCK|RELEASE_LOCK)\s*\(",
    },
    Rule {
        id: "mysql-connection",
        severity: "high",
        title: "Hard-coded MySQL connection",
        detail: "A connection name or MySQL driver is hard-coded in application code.",
        fix: "Use the default configured connection and pass the connection only at the boundary.",
        pattern: r#"(?i)(?:DB::connection|->connection)\s*\(\s*['"]mysql['"]\s*\)"#,
    },
    Rule {
        id: "schema-change",
        severity: "medium",
        title: "Existing migration mutates a table",
        detail: "Schema::table/change/after/first/enum/set/fullText/spatialIndex have different PostgreSQL behavior.",
        fix: "Generate a PostgreSQL baseline and review the alteration for the target.",
        pattern: r"(?i)Schema::table\s*\(|->(?:change|after|first|enum|set|fullText|spatialIndex|unsigned\w*|tinyInteger|mediumInteger)\s*\(",
    },
    Rule {
        id: "json-query",
        severity: "medium",
        title: "JSON query semantics need review",
        detail: "MySQL JSON functions differ from PostgreSQL json/jsonb path operators.",
        fix: "Choose json or jsonb deliberately and translate the path/containment operator.",
        pattern: r"(?i)\b(?:JSON_EXTRACT|JSON_CONTAINS|JSON_LENGTH|JSON_UNQUOTE)\s*\(",
    },
    Rule {
        id: "case-insensitive",
        severity: "medium",
        title: "Case-insensitive comparison depends on MySQL collation",
        detail: "PostgreSQL LIKE/equality is case-sensitive by default.",
        fix: "Use ILIKE, lower(), or citext after checking the original collation and unique indexes.",
        pattern: "(?i)\\b(?:LIKE|whereLike)\\b|utf8mb4[^\\s'\"]*ai_ci",
    },
];

struct FileHit {
    file: String,
    line: u32,
    text: String,
}

fn line_of(text: &str, offset: usize) -> u32 {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count() as u32
        + 1
}

fn source_version(root: &Path) -> (String, Option<DatabaseFinding>) {
    // Only the example file is read. Never pull real .env values into the
    // analysis payload, logs or reports.
    let env = std::fs::read_to_string(root.join(".env.example")).unwrap_or_default();
    if let Some(captures) = DB_CONNECTION.captures(&env) {
        let connection = captures[1].to_ascii_lowercase();
        if connection == "mysql" {
            return (
                "mysql (configured; live server version pending preflight)".to_string(),
                None,
            );
        }
        return (
            connection.clone(),
            Some(make_finding(
                "source-engine",
                "blocker",
                "Source connection is not supported",
                &format!(
                    "DB_CONNECTION={connection}. This migration path only supports MySQL 8.0/8.4; MariaDB and other engines are blocked."
                ),
                None,
                Some(".env.example".into()),
                None,
                Some("Use a MySQL 8.0/8.4 source endpoint.".into()),
            )),
        );
    }

    let database_config =
        std::fs::read_to_string(root.join("config/database.php")).unwrap_or_default();
    if database_config.contains("'mysql'") {
        (
            "mysql (detected in config/database.php; version pending)".to_string(),
            None,
        )
    } else {
        (
            "unknown".to_string(),
            Some(make_finding(
                "source-engine-unknown",
                "high",
                "Source engine could not be confirmed",
                "No DB_CONNECTION was found and config/database.php does not mention MySQL. The plan cannot guarantee a 1:1 source.",
                None,
                Some("config/database.php".into()),
                None,
                Some("Set DB_CONNECTION=mysql or provide an explicit source endpoint.".into()),
            )),
        )
    }
}

fn make_finding(
    rule_id: &str,
    severity: &str,
    title: &str,
    detail: &str,
    object_name: Option<String>,
    file: Option<String>,
    line: Option<u32>,
    proposed_fix: Option<String>,
) -> DatabaseFinding {
    let id = stable_id(
        "dbf",
        &[
            rule_id,
            severity,
            title,
            object_name.as_deref().unwrap_or(""),
            file.as_deref().unwrap_or(""),
            &line.unwrap_or_default().to_string(),
        ],
    );
    DatabaseFinding {
        id,
        rule_id: rule_id.to_string(),
        severity: severity.to_string(),
        title: title.to_string(),
        detail: detail.to_string(),
        object_name,
        file,
        line,
        proposed_fix,
        decision: "pending".to_string(),
    }
}

fn scan_source(root: &Path) -> Result<Vec<FileHit>> {
    let mut rules = Vec::new();
    for rule in RULES {
        rules.push((
            rule,
            Regex::new(rule.pattern)
                .map_err(|error| forge_core::CoreError::Other(format!("rule regex: {error}")))?,
        ));
    }

    let mut hits = Vec::new();
    for relative in walk_files(root)? {
        let path = relative.to_string_lossy().replace('\\', "/");
        if !path.ends_with(".php") {
            continue;
        }
        if !(path.starts_with("app/")
            || path.starts_with("database/migrations/")
            || path.starts_with("database/seeders/")
            || path.starts_with("routes/")
            || path.starts_with("config/")
            || path.starts_with("resources/views/"))
        {
            continue;
        }
        let Some(text) = read_text(root, &relative)? else {
            continue;
        };
        for (rule, regex) in &rules {
            for found in regex.find_iter(&text).take(80) {
                let line = line_of(&text, found.start());
                hits.push(FileHit {
                    file: path.clone(),
                    line,
                    text: format!("{}: {}", rule.id, found.as_str().trim()),
                });
            }
        }
    }
    Ok(hits)
}

fn map_type(
    kind: &str,
    nullable: bool,
    default: Option<&str>,
    name: &str,
) -> (String, Vec<String>, Option<DatabaseFinding>) {
    let lower = kind.to_ascii_lowercase();
    let mut notes = Vec::new();
    let mut finding = None;

    let target = match lower.as_str() {
        "id" => "bigint GENERATED BY DEFAULT AS IDENTITY".to_string(),
        "bigint" | "biginteger" | "bigincrements" | "foreignid" => "bigint".to_string(),
        "unsignedbiginteger" | "unsignedbigint" => {
            notes.push("Unsigned range is preserved with a CHECK constraint.".into());
            "bigint".to_string()
        }
        "integer" | "increments" | "mediuminteger" | "smallinteger" | "tinyinteger" => {
            if lower == "tinyinteger" && default == Some("1") {
                notes.push("TINYINT(1) is mapped to boolean because the default is 1.".into());
                "boolean".to_string()
            } else {
                "integer".to_string()
            }
        }
        "smallint" => "smallint".to_string(),
        "string" | "char" | "varchar" => {
            notes.push("The source length is not captured by the static extractor; confirm it against the live schema.".into());
            "text".to_string()
        }
        "text" | "mediumtext" | "longtext" | "tinytext" => "text".to_string(),
        "boolean" | "bool" => "boolean".to_string(),
        "decimal" | "numeric" => {
            notes.push(
                "Precision and scale must be read from the live schema before execution.".into(),
            );
            "numeric".to_string()
        }
        "float" => "real".to_string(),
        "double" | "doubleprecision" => "double precision".to_string(),
        "date" => "date".to_string(),
        "datetime" | "timestamp" => {
            notes.push("Timestamp timezone semantics must be confirmed; the generated type is timestamptz.".into());
            "timestamptz".to_string()
        }
        "timestamptz" => "timestamptz".to_string(),
        "time" => "time".to_string(),
        "year" => "smallint".to_string(),
        "json" | "jsonb" => {
            notes.push(
                "JSON is generated as jsonb; approve the normalization or request json.".into(),
            );
            "jsonb".to_string()
        }
        "uuid" => "uuid".to_string(),
        "ulid" => {
            notes.push(
                "ULID is stored as char(26) unless a UUID mapping is explicitly approved.".into(),
            );
            "char(26)".to_string()
        }
        "binary" | "varbinary" | "blob" | "mediumblob" | "longblob" => "bytea".to_string(),
        "enum" => {
            notes.push("ENUM needs an explicit PostgreSQL enum type or text + CHECK with the same labels and order.".into());
            finding = Some(make_finding(
                "enum",
                "high",
                "ENUM requires an explicit mapping",
                "The source labels and ordering are not present in the static migration extractor.",
                Some(name.to_string()),
                None,
                None,
                Some(
                    "Read the live column definition and generate a PostgreSQL enum or CHECK."
                        .into(),
                ),
            ));
            "text".to_string()
        }
        "set" => {
            notes.push("SET is not 1:1; use text[] + CHECK or a join table.".into());
            finding = Some(make_finding(
                "set",
                "high",
                "SET has no direct PostgreSQL type",
                "SET is a MySQL-specific multi-valued type.",
                Some(name.to_string()),
                None,
                None,
                Some(
                    "Choose text[] + CHECK or a normalized join table and record the decision."
                        .into(),
                ),
            ));
            "text[]".to_string()
        }
        "geometry" | "geography" | "point" | "linestring" | "polygon" => {
            notes.push("Spatial columns require PostGIS and SRID review.".into());
            finding = Some(make_finding(
                "spatial",
                "blocker",
                "Spatial column requires PostGIS",
                "The source spatial type and SRID must be preserved with PostGIS.",
                Some(name.to_string()),
                None,
                None,
                Some("Install PostGIS and map the type/SRID explicitly.".into()),
            ));
            "geometry".to_string()
        }
        "fulltext" => {
            notes.push("Full-text index requires tsvector/tsquery or pg_trgm.".into());
            finding = Some(make_finding(
                "fulltext",
                "high",
                "Full-text index requires a PostgreSQL design",
                "MySQL MATCH ... AGAINST and FULLTEXT indexes do not map 1:1.",
                Some(name.to_string()),
                None,
                None,
                Some(
                    "Create a tsvector column and GIN index, or pg_trgm, then test ranking.".into(),
                ),
            ));
            "tsvector".to_string()
        }
        _ => {
            notes.push(format!("Unknown source type `{kind}`; defaulted to text."));
            finding = Some(make_finding(
                "unknown-type",
                "blocker",
                "Unknown column type",
                &format!("Column `{name}` uses `{kind}`, which has no deterministic mapping."),
                Some(name.to_string()),
                None,
                None,
                Some("Inspect the live column and add an explicit mapping rule.".into()),
            ));
            "text".to_string()
        }
    };

    let mut target = target;
    if nullable && !target.contains("PRIMARY KEY") {
        target.push_str(" NULL");
    } else if !target.contains("PRIMARY KEY") {
        target.push_str(" NOT NULL");
    }

    if let Some(default) = default {
        if !default.is_empty() && !default.contains("CURRENT_TIMESTAMP") {
            if lower == "boolean" || lower == "tinyinteger" {
                if default == "1" || default.eq_ignore_ascii_case("true") {
                    target.push_str(" DEFAULT TRUE");
                } else if default == "0" || default.eq_ignore_ascii_case("false") {
                    target.push_str(" DEFAULT FALSE");
                }
            } else if default.parse::<i64>().is_ok() || default.parse::<f64>().is_ok() {
                target.push_str(&format!(" DEFAULT {default}"));
            } else if default.eq_ignore_ascii_case("null") {
                target.push_str(" DEFAULT NULL");
            } else if default.starts_with('\'') && default.ends_with('\'') {
                target.push_str(&format!(" DEFAULT {default}"));
            } else {
                target.push_str(&format!(" DEFAULT '{}'", default.replace('\'', "''")));
            }
        } else if default.contains("CURRENT_TIMESTAMP") {
            target.push_str(" DEFAULT CURRENT_TIMESTAMP");
        }
    }

    (target, notes, finding)
}

fn object_from_migration(migration: &MigrationInfo) -> (DatabaseObject, Vec<DatabaseFinding>) {
    let mut findings = Vec::new();
    let mut columns = Vec::new();
    for column in &migration.columns {
        let (target_type, notes, finding) = map_type(
            &column.kind,
            column.nullable,
            column.default.as_deref(),
            &column.name,
        );
        if let Some(mut finding) = finding {
            finding.object_name = Some(migration.table.clone());
            finding.file = Some(migration.file.clone());
            finding.line = Some(migration.line);
            findings.push(finding);
        }
        columns.push(DatabaseColumn {
            name: column.name.clone(),
            source_type: column.kind.clone(),
            target_type,
            nullable: column.nullable,
            default: column.default.clone(),
            unsigned: column.kind.to_ascii_lowercase().contains("unsigned"),
            notes,
        });
    }

    if columns.is_empty() {
        findings.push(make_finding(
            "empty-table",
            "blocker",
            "No columns were extracted for this table",
            "The migration may use a dynamic schema or an unsupported schema statement.",
            Some(migration.table.clone()),
            Some(migration.file.clone()),
            Some(migration.line),
            Some("Read SHOW CREATE TABLE from the live source and add the missing columns.".into()),
        ));
    }

    let status = if findings.iter().any(|finding| finding.severity == "blocker") {
        "blocked"
    } else if findings.is_empty() {
        "ready"
    } else {
        "review"
    };
    let risk = findings
        .iter()
        .map(|finding| finding.severity.as_str())
        .max_by_key(|severity| severity_rank(severity))
        .unwrap_or("low");

    (
        DatabaseObject {
            id: stable_id("dbo", &[&migration.table]),
            object_type: "table".to_string(),
            name: migration.table.clone(),
            target_name: migration.table.clone(),
            source_file: Some(migration.file.clone()),
            line: Some(migration.line),
            status: status.to_string(),
            risk: risk.to_string(),
            primary_key: migration
                .columns
                .iter()
                .filter(|column| column.kind == "id")
                .map(|column| column.name.clone())
                .collect(),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            columns,
            notes: Vec::new(),
        },
        findings,
    )
}

fn map_catalog_column(
    column: &crate::mysql::SourceColumn,
    table: &str,
) -> (String, Vec<String>, Option<DatabaseFinding>) {
    let lower = column.column_type.to_ascii_lowercase();
    let base = lower.split(['(', ' ']).next().unwrap_or("").to_string();
    let unsigned = lower.contains("unsigned");
    let mut notes = Vec::new();
    let mut finding = None;

    let target = match base.as_str() {
        "tinyint" if lower.contains("(1)") => "boolean".to_string(),
        "tinyint" | "smallint" | "mediumint" | "int" | "integer" => {
            if unsigned {
                notes.push(
                    "Unsigned range is widened and must be enforced with a CHECK >= 0.".into(),
                );
                if base == "int" || base == "integer" {
                    "bigint".to_string()
                } else {
                    "integer".to_string()
                }
            } else {
                "integer".to_string()
            }
        }
        "bigint" => {
            if unsigned {
                notes.push(
                    "UNSIGNED BIGINT is mapped to numeric(20,0) to preserve the full range.".into(),
                );
                "numeric(20,0)".to_string()
            } else {
                "bigint".to_string()
            }
        }
        "decimal" | "numeric" => lower
            .strip_prefix(base.as_str())
            .filter(|suffix| suffix.starts_with('('))
            .map(|suffix| format!("numeric{suffix}"))
            .unwrap_or_else(|| "numeric".to_string()),
        "float" => "real".to_string(),
        "double" => "double precision".to_string(),
        "char" | "varchar" => lower
            .strip_prefix(base.as_str())
            .filter(|suffix| suffix.starts_with('('))
            .map(|suffix| format!("{base}{suffix}"))
            .unwrap_or_else(|| "text".to_string()),
        "tinytext" | "text" | "mediumtext" | "longtext" => "text".to_string(),
        "binary" | "varbinary" | "blob" | "tinyblob" | "mediumblob" | "longblob" => {
            "bytea".to_string()
        }
        "bit" => lower
            .strip_prefix("bit")
            .filter(|suffix| suffix.starts_with('('))
            .map(|suffix| format!("bit{suffix}"))
            .unwrap_or_else(|| "bit(1)".to_string()),
        "date" => "date".to_string(),
        "datetime" => lower
            .strip_prefix("datetime")
            .filter(|suffix| suffix.starts_with('('))
            .map(|suffix| format!("timestamp{suffix}"))
            .unwrap_or_else(|| "timestamp".to_string()),
        "timestamp" => lower
            .strip_prefix("timestamp")
            .filter(|suffix| suffix.starts_with('('))
            .map(|suffix| format!("timestamptz{suffix}"))
            .unwrap_or_else(|| "timestamptz".to_string()),
        "time" => lower
            .strip_prefix("time")
            .filter(|suffix| suffix.starts_with('('))
            .map(|suffix| format!("time{suffix}"))
            .unwrap_or_else(|| "time".to_string()),
        "year" => "smallint".to_string(),
        "json" => {
            notes.push("JSON is generated as jsonb; approve normalization or request json.".into());
            "jsonb".to_string()
        }
        "enum" => {
            notes.push("ENUM needs an explicit PostgreSQL enum type or text + CHECK with the same labels and order.".into());
            finding = Some(make_finding(
                "enum",
                "high",
                "ENUM requires an explicit mapping",
                &format!("Column `{}` uses {}.", column.name, column.column_type),
                Some(table.to_string()),
                None,
                None,
                Some(
                    "Create a PostgreSQL enum or text + CHECK preserving labels and order.".into(),
                ),
            ));
            "text".to_string()
        }
        "set" => {
            notes.push("SET is not 1:1; use text[] + CHECK or a join table.".into());
            finding = Some(make_finding(
                "set",
                "high",
                "SET has no direct PostgreSQL type",
                &format!("Column `{}` uses {}.", column.name, column.column_type),
                Some(table.to_string()),
                None,
                None,
                Some(
                    "Choose text[] + CHECK or a normalized join table and record the decision."
                        .into(),
                ),
            ));
            "text[]".to_string()
        }
        "geometry" | "geography" | "point" | "linestring" | "polygon" | "multipolygon" => {
            notes.push("Spatial columns require PostGIS and SRID review.".into());
            finding = Some(make_finding(
                "spatial",
                "blocker",
                "Spatial column requires PostGIS",
                &format!("Column `{}` uses {}.", column.name, column.column_type),
                Some(table.to_string()),
                None,
                None,
                Some("Install PostGIS and map type/SRID explicitly.".into()),
            ));
            "geometry".to_string()
        }
        _ => {
            notes.push(format!(
                "Unknown source type `{}`; defaulted to text.",
                column.column_type
            ));
            finding = Some(make_finding(
                "unknown-type",
                "blocker",
                "Unknown column type",
                &format!("Column `{}` uses `{}`.", column.name, column.column_type),
                Some(table.to_string()),
                None,
                None,
                Some("Inspect the live column and add an explicit mapping rule.".into()),
            ));
            "text".to_string()
        }
    };

    let mut target = target;
    if column.extra.to_ascii_lowercase().contains("auto_increment")
        && (target == "bigint" || target == "integer" || target == "numeric(20,0)")
    {
        target.push_str(" GENERATED BY DEFAULT AS IDENTITY");
        notes.push("AUTO_INCREMENT becomes a PostgreSQL identity column; the sequence is synchronized after data copy.".into());
    }
    if column.nullable {
        target.push_str(" NULL");
    } else {
        target.push_str(" NOT NULL");
    }
    if let Some(default) = &column.default {
        let default = default.trim();
        if !default.is_empty() {
            if default.eq_ignore_ascii_case("CURRENT_TIMESTAMP")
                || default
                    .to_ascii_uppercase()
                    .starts_with("CURRENT_TIMESTAMP(")
            {
                target.push_str(" DEFAULT CURRENT_TIMESTAMP");
            } else if default.eq_ignore_ascii_case("NULL") {
                target.push_str(" DEFAULT NULL");
            } else if default.parse::<i64>().is_ok()
                || default.parse::<f64>().is_ok()
                || (default.starts_with('\'') && default.ends_with('\''))
            {
                target.push_str(&format!(" DEFAULT {default}"));
            } else {
                target.push_str(&format!(" DEFAULT '{}'", default.replace('\'', "''")));
            }
        }
    }
    if column.generation_expression.is_some() {
        finding = Some(make_finding(
            "generated-column",
            "high",
            "Generated column requires an expression review",
            &format!(
                "Column `{}` has a MySQL generation expression.",
                column.name
            ),
            Some(table.to_string()),
            None,
            None,
            Some(
                "Translate the expression and use GENERATED ALWAYS AS (...) STORED/VIRTUAL.".into(),
            ),
        ));
    }

    (target, notes, finding)
}

fn object_from_catalog(
    table: &crate::mysql::SourceTable,
) -> (DatabaseObject, Vec<DatabaseFinding>) {
    let mut findings = Vec::new();
    let mut columns = Vec::new();
    for column in &table.columns {
        let (target_type, notes, finding) = map_catalog_column(column, &table.name);
        if let Some(mut finding) = finding {
            finding.object_name = Some(table.name.clone());
            findings.push(finding);
        }
        columns.push(DatabaseColumn {
            name: column.name.clone(),
            source_type: column.column_type.clone(),
            target_type,
            nullable: column.nullable,
            default: column.default.clone(),
            unsigned: column.column_type.to_ascii_lowercase().contains("unsigned"),
            notes,
        });
    }
    if columns.is_empty() {
        findings.push(make_finding(
            "empty-table",
            "blocker",
            "No columns were discovered for this table",
            "The live catalog returned a table without columns.",
            Some(table.name.clone()),
            None,
            None,
            Some("Re-run the live catalog snapshot or exclude the object explicitly.".into()),
        ));
    }
    let status = if findings.iter().any(|finding| finding.severity == "blocker") {
        "blocked"
    } else if findings.is_empty() {
        "ready"
    } else {
        "review"
    };
    let risk = findings
        .iter()
        .map(|finding| finding.severity.as_str())
        .max_by_key(|severity| severity_rank(severity))
        .unwrap_or("low");
    (
        DatabaseObject {
            id: stable_id("dbo", &[&table.name]),
            object_type: "table".to_string(),
            name: table.name.clone(),
            target_name: table.name.clone(),
            source_file: None,
            line: None,
            status: status.to_string(),
            risk: risk.to_string(),
            columns,
            primary_key: table.primary_key.clone(),
            indexes: table
                .indexes
                .iter()
                .map(|index| crate::ir::DatabaseIndex {
                    name: index.name.clone(),
                    unique: index.unique,
                    method: if index.index_type.eq_ignore_ascii_case("FULLTEXT") {
                        "gin".into()
                    } else {
                        "btree".into()
                    },
                    columns: index
                        .columns
                        .iter()
                        .map(|column| crate::ir::DatabaseIndexColumn {
                            name: column.name.clone(),
                            prefix_length: column.prefix_length,
                        })
                        .collect(),
                    notes: if index.index_type.eq_ignore_ascii_case("FULLTEXT") {
                        vec![
                            "FULLTEXT index requires tsvector/tsquery design, not a plain index."
                                .into(),
                        ]
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
            foreign_keys: table
                .foreign_keys
                .iter()
                .map(|foreign| crate::ir::DatabaseForeignKey {
                    name: foreign.name.clone(),
                    columns: foreign.columns.clone(),
                    referenced_table: foreign.referenced_table.clone(),
                    referenced_columns: foreign.referenced_columns.clone(),
                    on_delete: foreign.on_delete.clone(),
                    on_update: foreign.on_update.clone(),
                })
                .collect(),
            notes: vec![format!(
                "MySQL engine {}; estimated rows {}; estimated bytes {}.",
                table.engine, table.row_estimate, table.data_bytes
            )],
        },
        findings,
    )
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "blocker" => 4,
        "high" => 3,
        "medium" => 2,
        "low" => 1,
        _ => 0,
    }
}

fn package_changes(analysis: &ProjectAnalysis) -> Vec<PackageChange> {
    let mut changes = Vec::new();
    let add = |changes: &mut Vec<PackageChange>,
               package: &str,
               proposed: Option<&str>,
               reason: &str,
               severity: &str| {
        if let Some(version) = analysis
            .composer
            .require
            .get(package)
            .or_else(|| analysis.composer.require_dev.get(package))
        {
            changes.push(PackageChange {
                package: package.to_string(),
                current: Some(version.clone()),
                proposed: proposed.map(ToString::to_string),
                reason: reason.to_string(),
                severity: severity.to_string(),
            });
        }
    };

    add(
        &mut changes,
        "grimzy/laravel-mysql-spatial",
        Some("clickbar/laravel-magellan"),
        "MySQL spatial helpers are not portable; use a PostGIS-aware package and update models.",
        "high",
    );
    add(
        &mut changes,
        "stancl/tenancy",
        None,
        "V1 supports one database per project. Review schema/database tenancy before running.",
        "high",
    );
    add(
        &mut changes,
        "spatie/laravel-backup",
        None,
        "Keep the package but configure pg_dump/pg_restore and verify restore.",
        "medium",
    );
    add(
        &mut changes,
        "spatie/db-dumper",
        None,
        "Keep the package but verify PostgreSQL dump/restore support.",
        "medium",
    );
    add(
        &mut changes,
        "doctrine/dbal",
        None,
        "Do not remove blindly; verify whether column changes still require it.",
        "low",
    );
    changes
}

pub fn analyze(
    root: &Path,
    analysis: &ProjectAnalysis,
    target_version: &str,
) -> Result<DatabaseAnalysis> {
    analyze_with_catalog(root, analysis, target_version, None)
}

pub fn analyze_with_catalog(
    root: &Path,
    analysis: &ProjectAnalysis,
    target_version: &str,
    catalog: Option<&crate::mysql::SourceCatalog>,
) -> Result<DatabaseAnalysis> {
    let profile = TargetDatabaseProfile::embedded(target_version)?;
    let (source_version, source_finding) = match catalog {
        Some(catalog) => (format!("mysql {}", catalog.server_version), None),
        None => source_version(root),
    };
    let mut findings = Vec::new();
    if let Some(finding) = source_finding {
        findings.push(finding);
    }
    if let Some(catalog) = catalog {
        if catalog.lower_case_table_names != 0 {
            findings.push(make_finding(
                "lower-case-table-names",
                "high",
                "MySQL folded table names",
                "lower_case_table_names is enabled; the live catalog may not preserve the code's identifier casing.",
                None,
                None,
                None,
                Some("Preserve the catalog names and quote every identifier in PostgreSQL.".into()),
            ));
        }
        if catalog
            .sql_mode
            .split(',')
            .any(|mode| mode.trim() == "NO_ZERO_DATE")
        {
            findings.push(make_finding(
                "no-zero-date",
                "high",
                "MySQL rejects zero dates",
                "NO_ZERO_DATE is enabled in the source sql_mode; validate existing values before copying.",
                None,
                None,
                None,
                Some("Run a date-range query and quarantine invalid dates before cutover.".into()),
            ));
        }
        for (kind, names) in [
            ("view", &catalog.views),
            ("trigger", &catalog.triggers),
            ("routine", &catalog.routines),
            ("event", &catalog.events),
        ] {
            for name in names {
                findings.push(make_finding(
                    &format!("{kind}-manual"),
                    "blocker",
                    &format!("{kind} requires manual translation"),
                    &format!(
                        "The source {kind} `{name}` is inventoried but not translated automatically in this version."
                    ),
                    Some(name.clone()),
                    None,
                    None,
                    Some(format!(
                        "Translate the {kind} to PostgreSQL and attach the reviewed artifact before cutover."
                    )),
                ));
            }
        }
        for table in &catalog.tables {
            if !table.engine.eq_ignore_ascii_case("InnoDB") {
                findings.push(make_finding(
                    "non-innodb-table",
                    "blocker",
                    "Table is not InnoDB",
                    &format!(
                        "Table `{}` uses engine `{}`; a consistent snapshot cannot be guaranteed for non-transactional engines.",
                        table.name, table.engine
                    ),
                    Some(table.name.clone()),
                    None,
                    None,
                    Some(
                        "Convert the table to InnoDB or freeze writes for the whole copy window."
                            .into(),
                    ),
                ));
            }
        }
    }

    let mut objects = Vec::new();
    if let Some(catalog) = catalog {
        for table in &catalog.tables {
            let (object, object_findings) = object_from_catalog(table);
            findings.extend(object_findings);
            objects.push(object);
        }
    } else {
        let mut migrations: BTreeMap<String, &MigrationInfo> = BTreeMap::new();
        for migration in &analysis.migrations {
            migrations
                .entry(migration.table.clone())
                .or_insert(migration);
        }
        for migration in migrations.values() {
            let (object, object_findings) = object_from_migration(migration);
            findings.extend(object_findings);
            objects.push(object);
        }
    }

    if objects.is_empty() {
        findings.push(make_finding(
            "no-tables",
            "blocker",
            "No migrations or tables were detected",
            "The database portability plan needs at least one table or a live schema snapshot.",
            None,
            Some("database/migrations".into()),
            None,
            Some(
                "Add a migration, schema dump, or live MySQL introspection before executing."
                    .into(),
            ),
        ));
    }

    for hit in scan_source(root)? {
        let rule = RULES
            .iter()
            .find(|rule| hit.text.starts_with(&format!("{}:", rule.id)));
        if let Some(rule) = rule {
            findings.push(make_finding(
                rule.id,
                rule.severity,
                rule.title,
                rule.detail,
                None,
                Some(hit.file),
                Some(hit.line),
                Some(rule.fix.to_string()),
            ));
        }
    }

    let packages = package_changes(analysis);
    let mut extensions = BTreeSet::new();
    for finding in &findings {
        match finding.rule_id.as_str() {
            "spatial" => {
                extensions.insert("postgis".to_string());
            }
            "fulltext" | "case-insensitive" => {
                extensions.insert("pg_trgm".to_string());
            }
            _ => {}
        }
    }
    if profile.preview {
        // The preview profile is intentionally not hidden; it must be visible
        // in the report so operators can reject it before cutover.
        findings.push(make_finding(
            "target-preview",
            "medium",
            "PostgreSQL 19 preview profile",
            "PostgreSQL 19 is not verified for production. Do not cut over until the integration matrix marks it verified.",
            None,
            None,
            None,
            Some("Use PostgreSQL 18 or complete the 19 verification matrix.".into()),
        ));
    }

    let mut summary = AnalysisSummary {
        tables: objects.len(),
        columns: objects.iter().map(|object| object.columns.len()).sum(),
        ..AnalysisSummary::default()
    };
    for finding in &findings {
        match finding.severity.as_str() {
            "blocker" => summary.blockers += 1,
            "high" => summary.high += 1,
            "medium" => summary.medium += 1,
            "low" => summary.low += 1,
            _ => {}
        }
    }
    for object in &objects {
        match object.status.as_str() {
            "ready" => summary.ready_objects += 1,
            "review" => summary.review_objects += 1,
            "blocked" => summary.blocked_objects += 1,
            _ => {}
        }
    }

    let mut hasher = Sha256::new();
    hasher.update(analysis.scan.tree_hash.as_bytes());
    hasher.update([0]);
    hasher.update(source_version.as_bytes());
    hasher.update([0]);
    hasher.update(target_version.as_bytes());
    hasher.update([0]);
    hasher.update(
        catalog
            .map(crate::mysql::SourceCatalog::fingerprint)
            .unwrap_or_default()
            .as_bytes(),
    );
    let source_fingerprint = hex::encode(hasher.finalize());

    Ok(DatabaseAnalysis {
        generated_at: now_iso(),
        project_name: analysis.scan.name.clone(),
        source_version,
        target_version: target_version.to_string(),
        source_fingerprint,
        target_profile: profile.version,
        objects,
        findings,
        required_extensions: extensions.into_iter().collect(),
        required_packages: packages,
        summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_laravel::extract::{ColumnInfo, MigrationInfo};
    use std::collections::BTreeMap;

    fn analysis() -> ProjectAnalysis {
        ProjectAnalysis {
            scan: forge_laravel::scanner::ProjectScan {
                name: "Acme".into(),
                root: ".".into(),
                laravel_version: Some("11.0.0".into()),
                laravel_constraint: Some("^11.0".into()),
                php_constraint: Some("^8.2".into()),
                is_git: true,
                file_count: 1,
                total_bytes: 1,
                tree_hash: "abc".into(),
                categories: Vec::new(),
                excluded: Vec::new(),
                warnings: Vec::new(),
            },
            composer: forge_laravel::ComposerInfo {
                name: "acme/app".into(),
                laravel_constraint: Some("^11.0".into()),
                laravel_version: Some("11.0.0".into()),
                php_constraint: Some("^8.2".into()),
                require: BTreeMap::new(),
                require_dev: BTreeMap::new(),
                scripts: Vec::new(),
                psr4: BTreeMap::new(),
                lock_package_count: 0,
            },
            routes: Vec::new(),
            models: Vec::new(),
            requests: Vec::new(),
            migrations: vec![MigrationInfo {
                table: "posts".into(),
                file: "database/migrations/create_posts.php".into(),
                columns: vec![
                    ColumnInfo {
                        name: "id".into(),
                        kind: "id".into(),
                        nullable: false,
                        default: None,
                    },
                    ColumnInfo {
                        name: "title".into(),
                        kind: "string".into(),
                        nullable: false,
                        default: None,
                    },
                    ColumnInfo {
                        name: "published".into(),
                        kind: "boolean".into(),
                        nullable: false,
                        default: Some("0".into()),
                    },
                ],
                line: 1,
            }],
            configs: Vec::new(),
            middleware: Vec::new(),
            events: Vec::new(),
            listeners: Vec::new(),
            jobs: Vec::new(),
            services: Vec::new(),
            notifications: Vec::new(),
            policies: Vec::new(),
            resources: Vec::new(),
            graph: forge_laravel::DependencyGraph {
                nodes: Vec::new(),
                edges: Vec::new(),
                cycles: Vec::new(),
            },
            risks: Vec::new(),
            unsupported: Vec::new(),
            generated_at: "now".into(),
        }
    }

    #[test]
    fn builds_tables_and_findings_without_writing() {
        let project = analysis();
        let dir = tempfile::tempdir().expect("temp");
        std::fs::write(dir.path().join(".env.example"), "DB_CONNECTION=mysql\n").expect("env");
        let result = analyze(dir.path(), &project, "18").expect("analysis");
        assert_eq!(result.target_version, "18");
        assert_eq!(result.objects.len(), 1);
        assert_eq!(result.objects[0].name, "posts");
        assert_eq!(result.objects[0].columns.len(), 3);
        assert!(
            !result
                .findings
                .iter()
                .any(|finding| finding.rule_id == "enum")
        );
        assert_eq!(result.summary.blockers, 0);
    }

    #[test]
    fn rejects_a_non_mysql_connection() {
        let project = analysis();
        let dir = tempfile::tempdir().expect("temp");
        std::fs::write(dir.path().join(".env.example"), "DB_CONNECTION=pgsql\n").expect("env");
        let result = analyze(dir.path(), &project, "18").expect("analysis");
        assert!(
            result
                .findings
                .iter()
                .any(|finding| finding.rule_id == "source-engine" && finding.severity == "blocker")
        );
    }
}
