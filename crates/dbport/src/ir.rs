use serde::{Deserialize, Serialize};

/// The portable database intermediate representation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseAnalysis {
    pub generated_at: String,
    pub project_name: String,
    pub source_version: String,
    pub target_version: String,
    pub source_fingerprint: String,
    pub target_profile: String,
    pub objects: Vec<DatabaseObject>,
    pub findings: Vec<DatabaseFinding>,
    pub required_extensions: Vec<String>,
    pub required_packages: Vec<PackageChange>,
    pub summary: AnalysisSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseObject {
    pub id: String,
    pub object_type: String,
    pub name: String,
    pub target_name: String,
    pub source_file: Option<String>,
    pub line: Option<u32>,
    pub status: String,
    pub risk: String,
    pub columns: Vec<DatabaseColumn>,
    #[serde(default)]
    pub primary_key: Vec<String>,
    #[serde(default)]
    pub indexes: Vec<DatabaseIndex>,
    #[serde(default)]
    pub foreign_keys: Vec<DatabaseForeignKey>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseIndex {
    pub name: String,
    pub unique: bool,
    pub method: String,
    pub columns: Vec<DatabaseIndexColumn>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseIndexColumn {
    pub name: String,
    pub prefix_length: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseForeignKey {
    pub name: String,
    pub columns: Vec<String>,
    pub referenced_table: String,
    pub referenced_columns: Vec<String>,
    pub on_delete: String,
    pub on_update: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseColumn {
    pub name: String,
    pub source_type: String,
    pub target_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    #[serde(default)]
    pub unsigned: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseFinding {
    pub id: String,
    pub rule_id: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub object_name: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub proposed_fix: Option<String>,
    pub decision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageChange {
    pub package: String,
    pub current: Option<String>,
    pub proposed: Option<String>,
    pub reason: String,
    pub severity: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnalysisSummary {
    pub tables: usize,
    pub columns: usize,
    pub blockers: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub ready_objects: usize,
    pub review_objects: usize,
    pub blocked_objects: usize,
}

impl DatabaseAnalysis {
    pub fn has_blockers(&self) -> bool {
        self.summary.blockers > 0
    }
}

pub fn stable_id(prefix: &str, parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    for part in parts {
        hasher.update([0]);
        hasher.update(part.as_bytes());
    }
    let digest = hasher.finalize();
    format!("{prefix}_{}", &hex::encode(digest)[..16])
}
