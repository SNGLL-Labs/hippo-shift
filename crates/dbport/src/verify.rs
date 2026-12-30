use forge_core::Result;
use sha2::{Digest, Sha256};

use crate::data::DataCopyTable;

fn sql_string(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn mysql_ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn pg_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn source_expr(source_type: &str, target_type: &str, ident: &str) -> String {
    let lower = source_type.to_ascii_lowercase();
    if lower.contains("binary") || lower.contains("blob") {
        return format!("LOWER(HEX({ident}))");
    }
    if target_type.contains("boolean") {
        return format!("CASE WHEN {ident} THEN 'true' ELSE 'false' END");
    }
    if lower.starts_with("datetime") || lower.starts_with("timestamp") {
        return format!("DATE_FORMAT({ident}, '%Y-%m-%dT%H:%i:%s.%f')");
    }
    if lower == "date" {
        return format!("DATE_FORMAT({ident}, '%Y-%m-%d')");
    }
    if lower.starts_with("time") {
        return format!("TIME_FORMAT({ident}, '%H:%i:%s.%f')");
    }
    format!("CAST({ident} AS CHAR)")
}

fn target_expr(target_type: &str, ident: &str) -> String {
    let lower = target_type.to_ascii_lowercase();
    if lower.contains("bytea") {
        return format!("encode({ident}, 'hex')");
    }
    if lower.contains("boolean") {
        return format!("CASE WHEN {ident} THEN 'true' ELSE 'false' END");
    }
    if lower.contains("timestamptz") || lower.contains("timestamp") {
        return format!("to_char({ident} AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US')");
    }
    if lower.starts_with("date") {
        return format!("to_char({ident}, 'YYYY-MM-DD')");
    }
    if lower.starts_with("time") {
        return format!("to_char({ident}, 'HH24:MI:SS.US')");
    }
    format!("{ident}::text")
}

pub fn source_json_query(table: &DataCopyTable) -> String {
    let pairs = table
        .columns
        .iter()
        .map(|column| {
            let ident = mysql_ident(&column.name);
            format!(
                "{}, {}",
                sql_string(&column.name),
                source_expr(&column.source_type, &column.target_type, &ident)
            )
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
        "SET time_zone = '+00:00'; SELECT JSON_OBJECT({pairs}) FROM {}{order}",
        mysql_ident(&table.name)
    )
}

pub fn target_json_query(table: &DataCopyTable) -> String {
    let pairs = table
        .columns
        .iter()
        .map(|column| {
            let ident = pg_ident(&column.name);
            format!(
                "{}, {}",
                sql_string(&column.name),
                target_expr(&column.target_type, &ident)
            )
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
                .map(|name| pg_ident(name))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    format!(
        "SELECT jsonb_build_object({pairs}) FROM {}{order}",
        pg_ident(&table.name)
    )
}

fn canonical_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => {
            if (text.starts_with('{') || text.starts_with('['))
                && let Ok(nested) = serde_json::from_str::<serde_json::Value>(text)
            {
                return canonical_value(&nested);
            }
            value.clone()
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(canonical_value).collect())
        }
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), canonical_value(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn canonical_json(value: &serde_json::Value) -> String {
    serde_json::to_string(&canonical_value(value)).unwrap_or_default()
}

/// Streaming canonical hash. Default is a multiset hash (order-independent,
/// duplicate-aware, O(1) memory); `sequential` is an exact SHA-256 over rows
/// in the order yielded by the query (use with `ORDER BY pk`).
#[derive(Debug, Clone)]
pub struct CanonicalHasher {
    sequential: Option<Sha256>,
    xor: [u8; 32],
    sum: [u64; 4],
    count: usize,
}

impl Default for CanonicalHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl CanonicalHasher {
    pub fn new() -> Self {
        Self {
            sequential: None,
            xor: [0u8; 32],
            sum: [0u64; 4],
            count: 0,
        }
    }

    pub fn sequential() -> Self {
        Self {
            sequential: Some(Sha256::new()),
            xor: [0u8; 32],
            sum: [0u64; 4],
            count: 0,
        }
    }

    pub fn update_line(&mut self, line: &str) -> Result<()> {
        let value = serde_json::from_str::<serde_json::Value>(line)
            .map_err(|error| forge_core::CoreError::Invalid(format!("data JSON: {error}")))?;
        let canonical = canonical_json(&value);
        if let Some(sequential) = self.sequential.as_mut() {
            sequential.update(canonical.as_bytes());
            sequential.update(b"\n");
            self.count += 1;
            return Ok(());
        }
        let mut hasher = Sha256::new();
        hasher.update(canonical.as_bytes());
        hasher.update(b"\n");
        let digest = hasher.finalize();
        for (index, byte) in digest.iter().enumerate() {
            self.xor[index] ^= byte;
        }
        for (lane, slot) in self.sum.iter_mut().enumerate() {
            let start = lane * 8;
            let mut bytes = [0u8; 8];
            bytes.copy_from_slice(&digest[start..start + 8]);
            *slot = slot.wrapping_add(u64::from_le_bytes(bytes));
        }
        self.count += 1;
        Ok(())
    }

    pub fn finalize(self) -> (String, usize) {
        if let Some(sequential) = self.sequential {
            return (hex::encode(sequential.finalize()), self.count);
        }
        let mut hasher = Sha256::new();
        hasher.update(format!("count:{}", self.count).as_bytes());
        hasher.update(b"\n");
        hasher.update(hex::encode(self.xor).as_bytes());
        hasher.update(b"\n");
        for lane in self.sum {
            hasher.update(format!("{lane:016x}").as_bytes());
        }
        (hex::encode(hasher.finalize()), self.count)
    }
}

pub fn canonical_hash(lines: impl IntoIterator<Item = String>) -> Result<(String, usize)> {
    let mut hasher = CanonicalHasher::new();
    for line in lines {
        hasher.update_line(&line)?;
    }
    Ok(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{DataCopyColumn, DataCopyTable};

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
                    name: "published".into(),
                    source_type: "tinyint(1)".into(),
                    target_type: "boolean NOT NULL".into(),
                },
            ],
        }
    }

    #[test]
    fn builds_canonical_queries_with_order() {
        let table = table();
        let source = source_json_query(&table);
        let target = target_json_query(&table);
        assert!(source.contains("JSON_OBJECT"));
        assert!(source.contains("ORDER BY `id`"));
        assert!(target.contains("jsonb_build_object"));
        assert!(target.contains("ORDER BY \"id\""));
        assert!(target.contains("CASE WHEN \"published\""));
    }

    #[test]
    fn hashes_rows_independently_of_order() {
        let (first, count) = canonical_hash(vec![
            r#"{"id":"1","published":"true"}"#.to_string(),
            r#"{"id":"2","published":"false"}"#.to_string(),
        ])
        .expect("hash");
        let (second, _) = canonical_hash(vec![
            r#"{"published":"false","id":"2"}"#.to_string(),
            r#"{"id":"1","published":"true"}"#.to_string(),
        ])
        .expect("hash");
        assert_eq!(first, second);
        assert_eq!(count, 2);
    }

    #[test]
    fn keeps_duplicate_row_multiplicity() {
        let (first, count) = canonical_hash(vec![
            r#"{"id":"1"}"#.to_string(),
            r#"{"id":"1"}"#.to_string(),
        ])
        .expect("hash");
        let (second, _) = canonical_hash(vec![r#"{"id":"1"}"#.to_string()]).expect("hash");
        assert_eq!(count, 2);
        assert_ne!(first, second);
    }

    #[test]
    fn canonicalizes_nested_json_strings() {
        let raw = r#"{"payload":"{\"b\":1,\"a\":2}"}"#;
        let (first, _) = canonical_hash(vec![raw.to_string()]).expect("hash");
        let (second, _) =
            canonical_hash(vec![r#"{"payload":"{\"a\":2,\"b\":1}"}"#.to_string()]).expect("hash");
        assert_eq!(first, second);
    }
}
