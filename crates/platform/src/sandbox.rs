use std::path::PathBuf;

use async_trait::async_trait;
use forge_core::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxHandle {
    pub run_id: String,
    pub root: PathBuf,
    pub work_dir: PathBuf,
    pub target_dir: PathBuf,
    pub database_name: Option<String>,
    pub drop_statement: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseKind {
    Postgres,
    MySql,
    Sqlite,
}

#[derive(Debug, Clone)]
pub struct DatabaseTarget {
    pub kind: DatabaseKind,
    pub existing_url: String,
}

#[async_trait]
pub trait Sandbox: Send + Sync {
    async fn provision(&self, run_id: &str) -> Result<SandboxHandle>;
    async fn destroy(&self, handle: &SandboxHandle) -> Result<()>;
}

/// Local sandbox: a per-run directory tree plus a named scratch database. The
/// database is never created implicitly; the caller must hold an approval for
/// the returned `CREATE DATABASE` statement.
pub struct NativeSandbox {
    pub base_dir: PathBuf,
    pub database: Option<DatabaseTarget>,
}

impl NativeSandbox {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            database: None,
        }
    }

    pub fn with_database(mut self, database: DatabaseTarget) -> Self {
        self.database = Some(database);
        self
    }
}

#[async_trait]
impl Sandbox for NativeSandbox {
    async fn provision(&self, run_id: &str) -> Result<SandboxHandle> {
        let safe_run: String = run_id
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
            .collect();
        let root = self.base_dir.join(&safe_run);
        let work_dir = root.join("work");
        let target_dir = root.join("target");
        std::fs::create_dir_all(&work_dir)?;
        std::fs::create_dir_all(&target_dir)?;

        let (database_name, drop_statement) = match &self.database {
            Some(target) => {
                let name = format!("lfa_{}", safe_run.to_ascii_lowercase());
                let drop = match target.kind {
                    DatabaseKind::Postgres => format!("DROP DATABASE IF EXISTS \"{name}\";"),
                    DatabaseKind::MySql => format!("DROP DATABASE IF EXISTS `{name}`;"),
                    DatabaseKind::Sqlite => String::new(),
                };
                (Some(name), Some(drop))
            }
            None => (None, None),
        };

        Ok(SandboxHandle {
            run_id: run_id.to_string(),
            root,
            work_dir,
            target_dir,
            database_name,
            drop_statement,
        })
    }

    async fn destroy(&self, handle: &SandboxHandle) -> Result<()> {
        if handle.root.exists() {
            std::fs::remove_dir_all(&handle.root)?;
        }
        Ok(())
    }
}

pub fn create_database_statement(kind: DatabaseKind, name: &str) -> String {
    match kind {
        DatabaseKind::Postgres => format!("CREATE DATABASE \"{name}\";"),
        DatabaseKind::MySql => format!("CREATE DATABASE `{name}`;"),
        DatabaseKind::Sqlite => format!("sqlite file at storage/app/{name}.sqlite (mode=rwc)"),
    }
}

pub fn is_safe_database_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 60
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn provisions_and_destroys_run_directories() {
        let base = tempfile::tempdir().expect("temp dir");
        let sandbox = NativeSandbox::new(base.path().to_path_buf());
        let handle = sandbox.provision("run/../01H").await.expect("provision");
        assert!(handle.work_dir.exists());
        assert!(handle.target_dir.exists());
        assert!(!handle.root.to_string_lossy().contains(".."));
        sandbox.destroy(&handle).await.expect("destroy");
        assert!(!handle.root.exists());
    }

    #[test]
    fn rejects_unsafe_database_names() {
        assert!(is_safe_database_name("lfa_01h_abc"));
        assert!(!is_safe_database_name("lfa; DROP DATABASE x"));
        assert!(!is_safe_database_name(""));
    }

    #[test]
    fn builds_kind_specific_statements() {
        assert_eq!(
            create_database_statement(DatabaseKind::Postgres, "lfa_1"),
            "CREATE DATABASE \"lfa_1\";"
        );
        assert_eq!(
            create_database_statement(DatabaseKind::MySql, "lfa_1"),
            "CREATE DATABASE `lfa_1`;"
        );
        assert!(!is_safe_database_name("lfa-name"));
    }

    #[test]
    fn sandbox_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<NativeSandbox>();
    }
}
