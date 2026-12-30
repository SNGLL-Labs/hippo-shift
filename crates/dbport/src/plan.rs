use forge_core::{CoreError, Result, ids::new_id, time::now_iso};
use serde::{Deserialize, Serialize};

use crate::ir::DatabaseAnalysis;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabasePlanTask {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub source_file: Option<String>,
    pub target_files: Vec<String>,
    pub depends_on: Vec<String>,
    pub complexity: String,
    pub risk: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabasePlanPhase {
    pub name: String,
    pub weight: f64,
    pub tasks: Vec<DatabasePlanTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabasePlanDraft {
    pub target_version: String,
    pub phases: Vec<DatabasePlanPhase>,
    pub blockers: usize,
    pub generated_at: String,
    pub total_tasks: usize,
}

impl DatabasePlanDraft {
    pub fn payload(&self) -> Result<String> {
        serde_json::to_string(self)
            .map_err(|error| CoreError::Other(format!("serializing database plan: {error}")))
    }
}

fn task(
    kind: &str,
    title: String,
    source: Option<String>,
    targets: Vec<String>,
    risk: &str,
) -> DatabasePlanTask {
    DatabasePlanTask {
        id: new_id(),
        kind: kind.to_string(),
        title,
        source_file: source,
        target_files: targets,
        depends_on: Vec::new(),
        complexity: if risk == "high" || risk == "blocker" {
            "high".into()
        } else {
            "medium".into()
        },
        risk: risk.to_string(),
    }
}

pub fn build_plan(analysis: &DatabaseAnalysis) -> DatabasePlanDraft {
    let mut phases = Vec::new();

    phases.push(DatabasePlanPhase {
        name: "Source and target preflight".into(),
        weight: 6.0,
        tasks: vec![
            task(
                "db_preflight",
                "Verify MySQL 8.0/8.4 read-only access and server settings".into(),
                None,
                Vec::new(),
                "low",
            ),
            task(
                "db_preflight",
                format!(
                    "Verify PostgreSQL {} and required extensions",
                    analysis.target_profile
                ),
                None,
                Vec::new(),
                if analysis.target_profile == "19" {
                    "high"
                } else {
                    "medium"
                },
            ),
        ],
    });

    let mut schema_tasks = Vec::new();
    for object in &analysis.objects {
        schema_tasks.push(task(
            "db_schema",
            format!("Create PostgreSQL table {}", object.name),
            object.source_file.clone(),
            vec![format!("database/postgresql/{}.sql", object.name)],
            &object.risk,
        ));
    }
    if schema_tasks.is_empty() {
        schema_tasks.push(task(
            "db_schema",
            "Resolve missing table inventory".into(),
            None,
            Vec::new(),
            "blocker",
        ));
    }
    phases.push(DatabasePlanPhase {
        name: "PostgreSQL schema".into(),
        weight: 18.0,
        tasks: schema_tasks,
    });

    phases.push(DatabasePlanPhase {
        name: "Laravel code and packages".into(),
        weight: 18.0,
        tasks: vec![
            task(
                "db_code",
                "Generate PostgreSQL baseline and archive MySQL migrations in the worktree".into(),
                Some("database/migrations".into()),
                vec![
                    "database/postgresql/schema.sql".into(),
                    "database/migrations".into(),
                ],
                "high",
            ),
            task(
                "db_code",
                "Propose configuration, raw SQL and query-builder changes".into(),
                Some("app".into()),
                vec!["config/database.php".into(), ".env.example".into()],
                "high",
            ),
            task(
                "db_package",
                "Review Composer packages and PostgreSQL extensions".into(),
                Some("composer.json".into()),
                vec!["composer.json".into(), "composer.lock".into()],
                if analysis.required_packages.is_empty() {
                    "low"
                } else {
                    "high"
                },
            ),
        ],
    });

    let mut data_tasks = Vec::new();
    for object in &analysis.objects {
        data_tasks.push(task(
            "db_data",
            format!("Copy and hash table {}", object.name),
            object.source_file.clone(),
            Vec::new(),
            &object.risk,
        ));
    }
    phases.push(DatabasePlanPhase {
        name: "Data copy".into(),
        weight: 20.0,
        tasks: data_tasks,
    });

    phases.push(DatabasePlanPhase {
        name: "Schema and data validation".into(),
        weight: 16.0,
        tasks: vec![
            task(
                "db_validate",
                "Compare normalized source mapping with the PostgreSQL catalog".into(),
                None,
                Vec::new(),
                "high",
            ),
            task(
                "db_validate",
                "Verify row counts, canonical hashes, FKs and sequences".into(),
                None,
                Vec::new(),
                "high",
            ),
        ],
    });

    phases.push(DatabasePlanPhase {
        name: "Application tests and replay".into(),
        weight: 12.0,
        tasks: vec![
            task(
                "db_validate",
                "Run PHPUnit/Pest and migrate:fresh --seed against PostgreSQL".into(),
                Some("tests".into()),
                Vec::new(),
                "high",
            ),
            task(
                "db_validate",
                "Replay critical API scenarios and compare responses".into(),
                Some("routes".into()),
                Vec::new(),
                "high",
            ),
        ],
    });

    phases.push(DatabasePlanPhase {
        name: "Cutover and rollback".into(),
        weight: 7.0,
        tasks: vec![
            task(
                "db_cutover",
                "Freeze writes, take final snapshot and verify fingerprints".into(),
                None,
                vec![".env".into()],
                "high",
            ),
            task(
                "db_cutover",
                "Switch DB_CONNECTION to pgsql and run smoke tests".into(),
                None,
                vec![".env".into()],
                "high",
            ),
            task(
                "db_cutover",
                "Document rollback to MySQL and the point of no return".into(),
                None,
                Vec::new(),
                "medium",
            ),
        ],
    });

    phases.push(DatabasePlanPhase {
        name: "Report and sign-off".into(),
        weight: 3.0,
        tasks: vec![task(
            "db_report",
            "Generate checksums, deviations, runbook and final report".into(),
            None,
            Vec::new(),
            "low",
        )],
    });

    let total_tasks = phases.iter().map(|phase| phase.tasks.len()).sum();
    DatabasePlanDraft {
        target_version: analysis.target_profile.clone(),
        phases,
        blockers: analysis.summary.blockers,
        generated_at: now_iso(),
        total_tasks,
    }
}
