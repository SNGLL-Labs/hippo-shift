use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const LEVEL_NAMES: [&str; 8] = [
    "Compilation",
    "Static analysis",
    "Unit tests",
    "Integration tests",
    "Functional tests",
    "Security",
    "Behaviour equivalence",
    "API compatibility",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceEntry {
    pub level: u8,
    pub name: String,
    pub state: String,
    pub summary: String,
    pub evidence: Value,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateReport {
    pub ready: bool,
    pub latest: Vec<EvidenceEntry>,
    pub missing: Vec<u8>,
    pub failed: Vec<u8>,
    pub summary: String,
}

/// A migration is ready only when each of the eight levels has a latest
/// passing evidence record. Older passes never override a newer failure.
pub fn gate(entries: &[EvidenceEntry]) -> GateReport {
    let mut latest: BTreeMap<u8, EvidenceEntry> = BTreeMap::new();
    for entry in entries {
        if !(1..=8).contains(&entry.level) {
            continue;
        }
        let replace = latest
            .get(&entry.level)
            .map(|current| {
                entry.created_at.as_deref().unwrap_or_default()
                    >= current.created_at.as_deref().unwrap_or_default()
            })
            .unwrap_or(true);
        if replace {
            latest.insert(entry.level, entry.clone());
        }
    }

    let missing: Vec<u8> = (1..=8)
        .filter(|level| !latest.contains_key(level))
        .collect();
    let failed: Vec<u8> = (1..=8)
        .filter(|level| {
            latest
                .get(level)
                .map(|entry| entry.state != "passed")
                .unwrap_or(false)
        })
        .collect();
    let ready = missing.is_empty() && failed.is_empty();
    let summary = if ready {
        "all eight validation levels have passing evidence".to_string()
    } else if !missing.is_empty() {
        format!(
            "evidence missing for level(s) {}; {} failed",
            join_levels(&missing),
            join_levels(&failed)
        )
    } else {
        format!("failed level(s): {}", join_levels(&failed))
    };

    GateReport {
        ready,
        latest: latest.into_values().collect(),
        missing,
        failed,
        summary,
    }
}

fn join_levels(levels: &[u8]) -> String {
    if levels.is_empty() {
        return "none".to_string();
    }
    levels
        .iter()
        .map(|level| level.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn requires_every_level() {
        let entries = vec![entry(1, "passed", "2026-01-01T00:00:00Z")];
        let report = gate(&entries);
        assert!(!report.ready);
        assert_eq!(report.missing.len(), 7);
    }

    #[test]
    fn newest_failure_overrides_an_older_pass() {
        let entries = vec![
            entry(2, "passed", "2026-01-01T00:00:00Z"),
            entry(2, "failed", "2026-02-01T00:00:00Z"),
        ];
        let report = gate(&entries);
        assert!(!report.ready);
        assert_eq!(report.failed, vec![2]);
        assert_eq!(report.latest[0].state, "failed");
    }

    #[test]
    fn all_passing_levels_open_the_gate() {
        let entries: Vec<_> = (1..=8)
            .map(|level| entry(level, "passed", "2026-01-01T00:00:00Z"))
            .collect();
        let report = gate(&entries);
        assert!(report.ready);
        assert!(report.missing.is_empty());
        assert!(report.failed.is_empty());
    }

    fn entry(level: u8, state: &str, created_at: &str) -> EvidenceEntry {
        EvidenceEntry {
            level,
            name: LEVEL_NAMES[level as usize - 1].to_string(),
            state: state.to_string(),
            summary: String::new(),
            evidence: json!({}),
            created_at: Some(created_at.to_string()),
        }
    }
}
