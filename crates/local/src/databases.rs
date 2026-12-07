//! Docker-backed local database engines. The app never pretends a database is
//! running: states come from `docker inspect`, logs from `docker logs`.

use forge_core::{CoreError, Result};
use forge_platform::{CommandSpec, process};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseEngine {
    pub id: &'static str,
    pub label: &'static str,
    pub image: &'static str,
    pub internal_port: u16,
    pub default_version: &'static str,
    pub data_path: &'static str,
}

pub const ENGINES: [DatabaseEngine; 6] = [
    DatabaseEngine {
        id: "postgres",
        label: "PostgreSQL",
        image: "postgres",
        internal_port: 5432,
        default_version: "17",
        data_path: "/var/lib/postgresql/data",
    },
    DatabaseEngine {
        id: "mysql",
        label: "MySQL",
        image: "mysql",
        internal_port: 3306,
        default_version: "8.4",
        data_path: "/var/lib/mysql",
    },
    DatabaseEngine {
        id: "mariadb",
        label: "MariaDB",
        image: "mariadb",
        internal_port: 3306,
        default_version: "11.4",
        data_path: "/var/lib/mysql",
    },
    DatabaseEngine {
        id: "mongo",
        label: "MongoDB",
        image: "mongo",
        internal_port: 27017,
        default_version: "7",
        data_path: "/data/db",
    },
    DatabaseEngine {
        id: "redis",
        label: "Redis",
        image: "redis",
        internal_port: 6379,
        default_version: "7",
        data_path: "/data",
    },
    DatabaseEngine {
        id: "valkey",
        label: "Valkey",
        image: "valkey/valkey",
        internal_port: 6379,
        default_version: "8",
        data_path: "/data",
    },
];

pub fn engine(id: &str) -> Result<&'static DatabaseEngine> {
    ENGINES
        .iter()
        .find(|engine| engine.id == id)
        .ok_or_else(|| CoreError::Invalid(format!("unknown database engine: {id}")))
}

async fn docker(args: Vec<String>) -> Result<process::ProcessOutput> {
    let spec = CommandSpec::new("docker").args(args).timeout(120);
    let output = process::run(&spec).await?;
    if !output.success {
        return Err(CoreError::Other(format!(
            "docker failed: {}",
            output.combined().trim()
        )));
    }
    Ok(output)
}

pub async fn versions(engine_id: &str) -> Result<Vec<String>> {
    let engine = engine(engine_id)?;
    let image_path = if engine.image.contains('/') {
        engine.image.to_string()
    } else {
        format!("library/{}", engine.image)
    };
    let url = format!("https://hub.docker.com/v2/repositories/{image_path}/tags?page_size=100");
    let response = reqwest::get(&url)
        .await
        .map_err(|error| CoreError::Other(format!("docker hub: {error}")))?
        .error_for_status()
        .map_err(|error| CoreError::Other(format!("docker hub: {error}")))?
        .json::<serde_json::Value>()
        .await
        .map_err(|error| CoreError::Other(format!("docker hub JSON: {error}")))?;
    let mut tags = response
        .get("results")
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.get("name").and_then(serde_json::Value::as_str))
                .filter(|name| {
                    name.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
                        && name.chars().filter(|ch| *ch == '.').count() <= 2
                })
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    tags.sort_by(|left, right| {
        let parse = |value: &str| {
            let mut parts = value
                .split('.')
                .map(|part| part.parse::<u64>().unwrap_or(0));
            (
                parts.next().unwrap_or(0),
                parts.next().unwrap_or(0),
                parts.next().unwrap_or(0),
            )
        };
        parse(right).cmp(&parse(left))
    });
    tags.dedup();
    tags.truncate(40);
    if tags.is_empty() {
        tags.push(engine.default_version.to_string());
    }
    Ok(tags)
}

#[allow(clippy::too_many_arguments)]
pub async fn create(
    engine_id: &str,
    version: &str,
    container_name: &str,
    port: u16,
    database_name: &str,
    username: &str,
    password: &str,
    volume: &str,
) -> Result<()> {
    let engine = engine(engine_id)?;
    let mut args = vec![
        "run".to_string(),
        "-d".to_string(),
        "--name".to_string(),
        container_name.to_string(),
        "--restart".to_string(),
        "unless-stopped".to_string(),
        "-p".to_string(),
        format!("127.0.0.1:{port}:{}", engine.internal_port),
        "-v".to_string(),
        format!("{volume}:{}", engine.data_path),
    ];
    let mut env = |key: &str, value: &str| {
        args.push("-e".into());
        args.push(format!("{key}={value}"));
    };
    match engine.id {
        "postgres" => {
            env("POSTGRES_DB", database_name);
            env("POSTGRES_USER", username);
            env("POSTGRES_PASSWORD", password);
        }
        "mysql" => {
            env("MYSQL_DATABASE", database_name);
            env("MYSQL_USER", username);
            env("MYSQL_PASSWORD", password);
            env("MYSQL_ROOT_PASSWORD", password);
        }
        "mariadb" => {
            env("MARIADB_DATABASE", database_name);
            env("MARIADB_USER", username);
            env("MARIADB_PASSWORD", password);
            env("MARIADB_ROOT_PASSWORD", password);
        }
        "mongo" => {
            env("MONGO_INITDB_ROOT_USERNAME", username);
            env("MONGO_INITDB_ROOT_PASSWORD", password);
            env("MONGO_INITDB_DATABASE", database_name);
        }
        "redis" => {}
        "valkey" => {}
        _ => return Err(CoreError::Invalid("unsupported engine".into())),
    }
    args.push(format!("{}:{version}", engine.image));
    if engine.id == "redis" {
        args.push("redis-server".into());
        args.push("--requirepass".into());
        args.push(password.to_string());
    }
    if engine.id == "valkey" {
        args.push("valkey-server".into());
        args.push("--requirepass".into());
        args.push(password.to_string());
    }
    docker(args).await?;
    Ok(())
}

pub async fn state(container_name: &str) -> Result<String> {
    let output = docker(vec![
        "inspect".into(),
        "-f".into(),
        "{{.State.Status}}".into(),
        container_name.into(),
    ])
    .await?;
    Ok(output.stdout.trim().to_string())
}

pub async fn start(container_name: &str) -> Result<()> {
    docker(vec!["start".into(), container_name.into()]).await?;
    Ok(())
}

pub async fn stop(container_name: &str) -> Result<()> {
    docker(vec!["stop".into(), container_name.into()]).await?;
    Ok(())
}

pub async fn remove(container_name: &str) -> Result<()> {
    docker(vec!["rm".into(), "-f".into(), container_name.into()]).await?;
    Ok(())
}

pub async fn remove_volume(volume: &str) -> Result<()> {
    docker(vec!["volume".into(), "rm".into(), volume.into()]).await?;
    Ok(())
}

pub async fn logs(container_name: &str) -> Result<String> {
    let output = docker(vec![
        "logs".into(),
        "--tail".into(),
        "200".into(),
        container_name.into(),
    ])
    .await?;
    Ok(output.combined())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_the_six_supported_engines() {
        assert_eq!(ENGINES.len(), 6);
        assert!(engine("postgres").is_ok());
        assert!(engine("valkey").is_ok());
        assert!(engine("oracle").is_err());
    }
}
