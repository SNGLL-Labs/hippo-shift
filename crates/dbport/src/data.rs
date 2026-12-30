use base64::{Engine, engine::general_purpose::STANDARD};
use forge_core::Result;

use crate::ir::DatabaseAnalysis;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataCopyColumn {
    pub name: String,
    pub source_type: String,
    pub target_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataCopyTable {
    pub name: String,
    pub primary_key: Vec<String>,
    pub columns: Vec<DataCopyColumn>,
}

pub fn copy_tables(analysis: &DatabaseAnalysis) -> Vec<DataCopyTable> {
    analysis
        .objects
        .iter()
        .filter(|object| object.object_type == "table" && !object.columns.is_empty())
        .map(|object| DataCopyTable {
            name: object.name.clone(),
            primary_key: object.primary_key.clone(),
            columns: object
                .columns
                .iter()
                .map(|column| DataCopyColumn {
                    name: column.name.clone(),
                    source_type: column.source_type.clone(),
                    target_type: column.target_type.clone(),
                })
                .collect(),
        })
        .collect()
}

fn mysql_ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn pg_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn is_binary(source_type: &str) -> bool {
    let lower = source_type.to_ascii_lowercase();
    let base = lower.split(['(', ' ']).next().unwrap_or("");
    matches!(
        base,
        "binary" | "varbinary" | "blob" | "tinyblob" | "mediumblob" | "longblob"
    )
}

/// Builds a batch-mode query whose fields are either `\N` or `B<base64>`.
/// Base64 keeps tabs/newlines out of the transport and avoids MySQL client
/// escaping differences across platforms.
pub fn mysql_select(table: &DataCopyTable) -> String {
    format!("SET time_zone = '+00:00'; {}", mysql_select_body(table))
}

pub fn mysql_select_body(table: &DataCopyTable) -> String {
    let expressions = table
        .columns
        .iter()
        .map(|column| {
            let ident = mysql_ident(&column.name);
            let value = if is_binary(&column.source_type) {
                format!("TO_BASE64({ident})")
            } else {
                format!("TO_BASE64(CAST({ident} AS CHAR))")
            };
            format!("IF({ident} IS NULL, '\\\\N', CONCAT('B', REPLACE({value}, '\\n', '')))")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let order = if table.primary_key.is_empty() {
        String::new()
    } else {
        format!(
            " ORDER BY {}",
            table
                .primary_key
                .iter()
                .map(|name| mysql_ident(name))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    format!(
        "SELECT {expressions} FROM {}{order}",
        mysql_ident(&table.name)
    )
}

fn escape_copy(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn decode_value(value: &str, target_type: &str) -> Result<String> {
    if value == "\\N" {
        return Ok("\\N".to_string());
    }
    let encoded = value
        .strip_prefix('B')
        .ok_or_else(|| forge_core::CoreError::Invalid("unexpected MySQL data field".into()))?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|error| forge_core::CoreError::Invalid(format!("base64 data field: {error}")))?;
    if target_type.to_ascii_lowercase().contains("bytea") {
        return Ok(format!("\\\\x{}", hex::encode(bytes)));
    }
    let text = String::from_utf8(bytes).map_err(|error| {
        forge_core::CoreError::Invalid(format!("non-UTF-8 text field in data copy: {error}"))
    })?;
    Ok(escape_copy(&text))
}

pub fn copy_line(line: &str, table: &DataCopyTable) -> Result<String> {
    let fields = line.split('\t').collect::<Vec<_>>();
    if fields.len() != table.columns.len() {
        return Err(forge_core::CoreError::Invalid(format!(
            "table {} returned {} fields for {} columns",
            table.name,
            fields.len(),
            table.columns.len()
        )));
    }
    fields
        .iter()
        .zip(&table.columns)
        .map(|(value, column)| decode_value(value, &column.target_type))
        .collect::<Result<Vec<_>>>()
        .map(|values| values.join("\t"))
}

pub fn copy_script(table: &DataCopyTable, file: &std::path::Path) -> Result<String> {
    let columns = table
        .columns
        .iter()
        .map(|column| pg_ident(&column.name))
        .collect::<Vec<_>>()
        .join(", ");
    let path = file
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\'', "''");
    Ok(format!(
        "\\set ON_ERROR_STOP on\nBEGIN;\n\\copy {} ({}) FROM '{}' WITH (FORMAT text, NULL '\\N');\nCOMMIT;\n",
        pg_ident(&table.name),
        columns,
        path
    ))
}

/// One truncate for the whole table set. Emptying every table in a single
/// statement is the only truncate form that works when FKs already exist.
pub fn truncate_all_script(tables: &[DataCopyTable]) -> String {
    let names = tables
        .iter()
        .map(|table| pg_ident(&table.name))
        .collect::<Vec<_>>()
        .join(", ");
    format!("\\set ON_ERROR_STOP on\nBEGIN;\nTRUNCATE TABLE {names} CASCADE;\nCOMMIT;\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> DataCopyTable {
        DataCopyTable {
            name: "posts".into(),
            primary_key: vec!["id".into()],
            columns: vec![
                DataCopyColumn {
                    name: "id".into(),
                    source_type: "bigint".into(),
                    target_type: "bigint NOT NULL".into(),
                },
                DataCopyColumn {
                    name: "title".into(),
                    source_type: "string".into(),
                    target_type: "text".into(),
                },
                DataCopyColumn {
                    name: "payload".into(),
                    source_type: "blob".into(),
                    target_type: "bytea".into(),
                },
            ],
        }
    }

    #[test]
    fn builds_a_hex_safe_select() {
        let query = mysql_select(&table());
        assert!(query.contains("SET time_zone = '+00:00'"));
        assert!(query.contains("TO_BASE64(CAST(`title` AS CHAR))"));
        assert!(query.contains("ORDER BY `id`"));
        assert!(query.contains("TO_BASE64(`payload`)"));
        assert!(query.contains("REPLACE"));
    }

    #[test]
    fn decodes_null_text_and_binary_fields() {
        let line = format!(
            "\\N\tB{}\tB{}",
            STANDARD.encode("hola\tmundo"),
            STANDARD.encode([0x00, 0xff])
        );
        let result = copy_line(&line, &table()).expect("line");
        assert!(result.contains("\\N"));
        assert!(result.contains("hola\\tmundo"));
        assert!(result.contains("\\\\x00ff"));
    }

    #[test]
    fn rejects_wrong_field_count() {
        assert!(copy_line("only-one", &table()).is_err());
    }

    #[test]
    fn script_quotes_names_and_path() {
        let script =
            copy_script(&table(), std::path::Path::new("C:/tmp/it's.copy")).expect("script");
        assert!(script.contains("\\copy \"posts\" (\"id\", \"title\", \"payload\")"));
        assert!(script.contains("it''s.copy"));
        assert!(script.contains("NULL '\\N'"));
    }
}
