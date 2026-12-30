use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::install::InstallSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolId {
    Php,
    Composer,
    LaravelCli,
    Rustc,
    Cargo,
    Git,
    Node,
    Pnpm,
    Npm,
    Flutter,
    Psql,
    Mysql,
    PgDump,
    PgRestore,
    PgIsready,
    Mysqldump,
    Mysqladmin,
}

impl ToolId {
    pub const ALL: [ToolId; 17] = [
        ToolId::Php,
        ToolId::Composer,
        ToolId::LaravelCli,
        ToolId::Rustc,
        ToolId::Cargo,
        ToolId::Git,
        ToolId::Node,
        ToolId::Pnpm,
        ToolId::Npm,
        ToolId::Flutter,
        ToolId::Psql,
        ToolId::Mysql,
        ToolId::PgDump,
        ToolId::PgRestore,
        ToolId::PgIsready,
        ToolId::Mysqldump,
        ToolId::Mysqladmin,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ToolId::Php => "php",
            ToolId::Composer => "composer",
            ToolId::LaravelCli => "laravel",
            ToolId::Rustc => "rustc",
            ToolId::Cargo => "cargo",
            ToolId::Git => "git",
            ToolId::Node => "node",
            ToolId::Pnpm => "pnpm",
            ToolId::Npm => "npm",
            ToolId::Flutter => "flutter",
            ToolId::Psql => "psql",
            ToolId::Mysql => "mysql",
            ToolId::PgDump => "pg_dump",
            ToolId::PgRestore => "pg_restore",
            ToolId::PgIsready => "pg_isready",
            ToolId::Mysqldump => "mysqldump",
            ToolId::Mysqladmin => "mysqladmin",
        }
    }
}

pub struct ToolSpec {
    pub id: ToolId,
    pub bin: &'static str,
    pub version_args: &'static [&'static str],
    pub min_version: Option<&'static str>,
    pub required: bool,
    pub note: &'static str,
    pub install: InstallSpec,
}

fn tool(
    id: ToolId,
    bin: &'static str,
    version_args: &'static [&'static str],
    min_version: Option<&'static str>,
    required: bool,
    note: &'static str,
    install: InstallSpec,
) -> ToolSpec {
    ToolSpec {
        id,
        bin,
        version_args,
        min_version,
        required,
        note,
        install,
    }
}

static REGISTRY: LazyLock<Vec<ToolSpec>> = LazyLock::new(|| {
    vec![
        tool(
            ToolId::Php,
            "php",
            &["--version"],
            Some("8.2.0"),
            true,
            "Laravel 11 needs PHP 8.2+; Laravel 13 targets PHP 8.3+.",
            InstallSpec::windows("PHP.PHP.8.3")
                .macos("php@8.3")
                .linux("php8.3-cli"),
        ),
        tool(
            ToolId::Composer,
            "composer",
            &["--version"],
            Some("2.7.0"),
            true,
            "Composer resolves and installs PHP dependencies.",
            InstallSpec::windows("Composer.Composer")
                .macos("composer")
                .linux("composer"),
        ),
        tool(
            ToolId::LaravelCli,
            "laravel",
            &["--version"],
            None,
            false,
            "The official Laravel CLI scaffolds and runs Laravel for Rust applications.",
            InstallSpec::manual(
                "Install from https://laravel.com/docs/rust/installation (install.sh or install.ps1).",
            ),
        ),
        tool(
            ToolId::Rustc,
            "rustc",
            &["--version"],
            Some("1.99.0"),
            true,
            "Laravel for Rust requires Rust 1.99 or later.",
            InstallSpec::manual("Install rustup from https://rustup.rs and run rustup update."),
        ),
        tool(
            ToolId::Cargo,
            "cargo",
            &["--version"],
            Some("1.99.0"),
            true,
            "Cargo builds and tests the generated Rust backend.",
            InstallSpec::manual("Install rustup from https://rustup.rs and run rustup update."),
        ),
        tool(
            ToolId::Git,
            "git",
            &["--version"],
            Some("2.30.0"),
            true,
            "Git worktrees keep the original project untouched.",
            InstallSpec::windows("Git.Git").macos("git").linux("git"),
        ),
        tool(
            ToolId::Node,
            "node",
            &["--version"],
            Some("20.0.0"),
            true,
            "The frontend toolchain of Laravel for Rust applications uses Node.js.",
            InstallSpec::windows("OpenJS.NodeJS.LTS")
                .macos("node@20")
                .linux("nodejs"),
        ),
        tool(
            ToolId::Pnpm,
            "pnpm",
            &["--version"],
            Some("9.0.0"),
            true,
            "Package manager used by this repository and by Laravel for Rust frontends.",
            InstallSpec::windows("pnpm.pnpm")
                .macos("pnpm")
                .linux("pnpm"),
        ),
        tool(
            ToolId::Npm,
            "npm",
            &["--version"],
            Some("10.0.0"),
            false,
            "Fallback package manager when pnpm is unavailable.",
            InstallSpec::manual("npm ships with Node.js."),
        ),
        tool(
            ToolId::Flutter,
            "flutter",
            &["--version"],
            Some("3.24.0"),
            false,
            "Optional: required only to validate Flutter API compatibility.",
            InstallSpec::manual(
                "Install Flutter from https://docs.flutter.dev/get-started/install.",
            ),
        ),
        tool(
            ToolId::Psql,
            "psql",
            &["--version"],
            Some("14.0.0"),
            false,
            "Optional: needed to create scratch PostgreSQL databases for validation.",
            InstallSpec::windows("PostgreSQL.PostgreSQL.16")
                .macos("postgresql@16")
                .linux("postgresql"),
        ),
        tool(
            ToolId::Mysql,
            "mysql",
            &["--version"],
            Some("8.0.0"),
            false,
            "Optional: needed to create scratch MySQL databases for validation.",
            InstallSpec::windows("Oracle.MySQL")
                .macos("mysql")
                .linux("mysql-server"),
        ),
        tool(
            ToolId::PgDump,
            "pg_dump",
            &["--version"],
            Some("18.0.0"),
            false,
            "Optional: PostgreSQL backup and restore for database portability validation.",
            InstallSpec::windows("PostgreSQL.PostgreSQL.18")
                .macos("postgresql@18")
                .linux("postgresql-client"),
        ),
        tool(
            ToolId::PgRestore,
            "pg_restore",
            &["--version"],
            Some("18.0.0"),
            false,
            "Optional: PostgreSQL restore for database portability validation.",
            InstallSpec::windows("PostgreSQL.PostgreSQL.18")
                .macos("postgresql@18")
                .linux("postgresql-client"),
        ),
        tool(
            ToolId::PgIsready,
            "pg_isready",
            &["--version"],
            Some("18.0.0"),
            false,
            "Optional: PostgreSQL preflight and health checks.",
            InstallSpec::windows("PostgreSQL.PostgreSQL.18")
                .macos("postgresql@18")
                .linux("postgresql-client"),
        ),
        tool(
            ToolId::Mysqldump,
            "mysqldump",
            &["--version"],
            Some("8.0.0"),
            false,
            "Optional: MySQL backup and data preflight for database portability.",
            InstallSpec::windows("Oracle.MySQL")
                .macos("mysql")
                .linux("mysql-client"),
        ),
        tool(
            ToolId::Mysqladmin,
            "mysqladmin",
            &["--version"],
            Some("8.0.0"),
            false,
            "Optional: MySQL preflight and health checks.",
            InstallSpec::windows("Oracle.MySQL")
                .macos("mysql")
                .linux("mysql-client"),
        ),
    ]
});

pub fn registry() -> &'static [ToolSpec] {
    REGISTRY.as_slice()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_every_tool_once() {
        let specs = registry();
        assert_eq!(specs.len(), ToolId::ALL.len());
        for id in ToolId::ALL {
            assert_eq!(specs.iter().filter(|spec| spec.id == id).count(), 1);
        }
    }

    #[test]
    fn every_required_tool_declares_a_minimum_version() {
        for spec in registry().iter().filter(|spec| spec.required) {
            assert!(
                spec.min_version.is_some(),
                "{} is required but has no minimum version",
                spec.id.as_str()
            );
        }
    }
}
