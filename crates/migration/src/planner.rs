use std::collections::{BTreeMap, BTreeSet};

use forge_core::{CoreError, Result, ids::new_id, time::now_iso};
use forge_laravel::ProjectAnalysis;
use serde::{Deserialize, Serialize};

use crate::util;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanTask {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub source_file: Option<String>,
    pub target_files: Vec<String>,
    pub depends_on: Vec<String>,
    pub complexity: String,
    pub risk: String,
}

impl PlanTask {
    fn new(
        kind: &str,
        title: String,
        source_file: Option<String>,
        target_files: Vec<String>,
        depends_on: Vec<String>,
        complexity: &str,
        risk: &str,
    ) -> Self {
        Self {
            id: new_id(),
            kind: kind.to_string(),
            title,
            source_file,
            target_files,
            depends_on,
            complexity: complexity.to_string(),
            risk: risk.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanPhase {
    pub name: String,
    pub weight: f64,
    pub tasks: Vec<PlanTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanDraft {
    pub phases: Vec<PlanPhase>,
    pub unsupported: Vec<String>,
    pub generated_at: String,
    pub total_tasks: usize,
}

impl PlanDraft {
    pub fn payload(&self) -> Result<String> {
        serde_json::to_string(self)
            .map_err(|error| CoreError::Other(format!("serializing plan: {error}")))
    }
}

const PHASE_NAMES: [(&str, f64); 16] = [
    ("Preparation", 4.0),
    ("Configuration", 4.0),
    ("Models", 9.0),
    ("Relationships and persistence", 6.0),
    ("Validation and DTOs", 9.0),
    ("Services", 8.0),
    ("Controllers", 15.0),
    ("Routes", 8.0),
    ("Middleware", 6.0),
    ("Authentication and authorization", 6.0),
    ("Jobs and queues", 4.0),
    ("Events and notifications", 4.0),
    ("External integrations", 5.0),
    ("Files and storage", 4.0),
    ("Tests", 5.0),
    ("Full validation", 3.0),
];

pub fn build_plan(analysis: &ProjectAnalysis) -> PlanDraft {
    let mut model_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut phases: Vec<PlanPhase> = Vec::new();

    phases.push(PlanPhase {
        name: PHASE_NAMES[0].0.to_string(),
        weight: PHASE_NAMES[0].1,
        tasks: vec![PlanTask::new(
            "scaffold",
            "Create the Laravel for Rust 0.2.0 project skeleton".to_string(),
            None,
            vec!["Cargo.toml".into(), "src/app.rs".into()],
            vec![],
            "low",
            "low",
        )],
    });

    phases.push(PlanPhase {
        name: PHASE_NAMES[1].0.to_string(),
        weight: PHASE_NAMES[1].1,
        tasks: vec![PlanTask::new(
            "config",
            "Port configuration and environment keys".to_string(),
            analysis
                .scan
                .categories
                .iter()
                .find(|category| category.category == "config")
                .map(|category| format!("{} config files", category.count)),
            vec!["src/config/".into()],
            vec![],
            "medium",
            "medium",
        )],
    });

    let mut model_tasks = Vec::new();
    for model in &analysis.models {
        let id = new_id();
        model_ids.insert(model.class.clone(), id.clone());
        let complexity = if model.relations.len() > 2 {
            "high"
        } else if model.relations.is_empty() {
            "low"
        } else {
            "medium"
        };
        model_tasks.push(PlanTask {
            id,
            kind: "model".into(),
            title: format!("Convert {} model", model.class),
            source_file: Some(model.file.clone()),
            target_files: vec![format!("src/models/{}.rs", util::snake_case(&model.class))],
            depends_on: vec![],
            complexity: complexity.to_string(),
            risk: if model.casts.is_empty() {
                "low".into()
            } else {
                "medium".into()
            },
        });
    }
    phases.push(PlanPhase {
        name: PHASE_NAMES[2].0.to_string(),
        weight: PHASE_NAMES[2].1,
        tasks: ensure_tasks(model_tasks, "model", "Confirm no models require conversion"),
    });

    let mut relation_tasks = Vec::new();
    for model in analysis
        .models
        .iter()
        .filter(|model| !model.relations.is_empty())
    {
        let dependency = model_ids.get(&model.class).cloned().into_iter().collect();
        relation_tasks.push(PlanTask::new(
            "relation",
            format!("Port relationships for {}", model.class),
            Some(model.file.clone()),
            vec![format!("src/models/{}.rs", util::snake_case(&model.class))],
            dependency,
            "medium",
            if model
                .relations
                .iter()
                .any(|relation| relation.kind != "belongsTo")
            {
                "high"
            } else {
                "low"
            },
        ));
    }
    phases.push(PlanPhase {
        name: PHASE_NAMES[3].0.to_string(),
        weight: PHASE_NAMES[3].1,
        tasks: ensure_tasks(
            relation_tasks,
            "relation",
            "Confirm no relationships require conversion",
        ),
    });

    let request_tasks = analysis
        .requests
        .iter()
        .map(|request| {
            PlanTask::new(
                "request",
                format!("Convert {} validation", request.class),
                Some(request.file.clone()),
                vec![format!(
                    "src/http/requests/{}.rs",
                    util::snake_case(&request.class)
                )],
                vec![],
                "medium",
                if request.rules.values().any(|rule| {
                    rule.contains("exists") || rule.contains("unique") || rule.contains("array")
                }) {
                    "high"
                } else {
                    "low"
                },
            )
        })
        .collect::<Vec<_>>();
    phases.push(PlanPhase {
        name: PHASE_NAMES[4].0.to_string(),
        weight: PHASE_NAMES[4].1,
        tasks: ensure_tasks(
            request_tasks,
            "request",
            "Confirm no form requests require conversion",
        ),
    });

    phases.push(category_phase(
        analysis,
        5,
        "service",
        "Port {count} service classes",
    ));
    phases.push(controller_phase(analysis, 6, &model_ids));
    phases.push(routes_phase(analysis, 7));
    phases.push(category_phase(
        analysis,
        8,
        "middleware",
        "Port {count} middleware classes",
    ));
    phases.push(auth_phase(analysis, 9));
    phases.push(category_phase(
        analysis,
        10,
        "job",
        "Port {count} queued jobs",
    ));
    phases.push(events_phase(analysis, 11));
    phases.push(code_risk_phase(
        analysis,
        12,
        "code:http-client",
        "Verify outbound HTTP integrations",
    ));
    phases.push(code_risk_phase(
        analysis,
        13,
        "code:storage",
        "Map filesystem and storage usage",
    ));

    phases.push(PlanPhase {
        name: PHASE_NAMES[14].0.to_string(),
        weight: PHASE_NAMES[14].1,
        tasks: ensure_tasks(
            vec![PlanTask::new(
                "tests",
                analysis
                    .scan
                    .categories
                    .iter()
                    .find(|category| category.category == "tests")
                    .map(|category| format!("Port {} test files", category.count))
                    .unwrap_or_else(|| "Add target tests".to_string()),
                None,
                vec!["tests/".into()],
                vec![],
                "high",
                "medium",
            )],
            "tests",
            "Add target tests",
        ),
    });

    phases.push(PlanPhase {
        name: PHASE_NAMES[15].0.to_string(),
        weight: PHASE_NAMES[15].1,
        tasks: vec![PlanTask::new(
            "validation",
            "Compile, test and compare PHP and Rust endpoints".to_string(),
            None,
            vec!["src/".into()],
            vec![],
            "high",
            "high",
        )],
    });

    let total_tasks = phases.iter().map(|phase| phase.tasks.len()).sum();

    PlanDraft {
        phases,
        unsupported: analysis.unsupported.clone(),
        generated_at: now_iso(),
        total_tasks,
    }
}

fn ensure_tasks(tasks: Vec<PlanTask>, kind: &str, title: &str) -> Vec<PlanTask> {
    if tasks.is_empty() {
        vec![PlanTask::new(
            kind,
            title.to_string(),
            None,
            vec![],
            vec![],
            "low",
            "low",
        )]
    } else {
        tasks
    }
}

fn category_phase(analysis: &ProjectAnalysis, index: usize, kind: &str, title: &str) -> PlanPhase {
    let category = analysis
        .scan
        .categories
        .iter()
        .find(|category| category.category == kind || category.category == format!("{kind}s"));

    let tasks = match category {
        Some(category) => vec![PlanTask::new(
            kind,
            title.replace("{count}", &category.count.to_string()),
            None,
            vec![],
            vec![],
            if category.count > 10 {
                "high"
            } else {
                "medium"
            },
            "medium",
        )],
        None => Vec::new(),
    };

    PlanPhase {
        name: PHASE_NAMES[index].0.to_string(),
        weight: PHASE_NAMES[index].1,
        tasks: ensure_tasks(tasks, kind, "Confirm this phase is not needed"),
    }
}

fn controller_phase(
    analysis: &ProjectAnalysis,
    index: usize,
    model_ids: &BTreeMap<String, String>,
) -> PlanPhase {
    let mut controllers: BTreeSet<String> = BTreeSet::new();
    for route in &analysis.routes {
        if let Some(handler) = &route.handler {
            if let Some((controller, _)) = handler.split_once('@') {
                controllers.insert(controller.to_string());
            }
        }
    }

    let tasks = controllers
        .into_iter()
        .map(|controller| {
            let module = util::handler_module(&controller);
            let base = util::struct_name(&controller);
            let base = base.trim_end_matches("Controller");
            let depends_on = model_ids.get(base).cloned().into_iter().collect();
            PlanTask::new(
                "controller",
                format!("Convert {controller}"),
                None,
                vec![format!("src/http/handlers/{module}.rs")],
                depends_on,
                "high",
                "medium",
            )
        })
        .collect::<Vec<_>>();

    PlanPhase {
        name: PHASE_NAMES[index].0.to_string(),
        weight: PHASE_NAMES[index].1,
        tasks: ensure_tasks(
            tasks,
            "controller",
            "Confirm no controllers require conversion",
        ),
    }
}

fn routes_phase(analysis: &ProjectAnalysis, index: usize) -> PlanPhase {
    let mut sources: BTreeSet<String> = BTreeSet::new();
    for route in &analysis.routes {
        sources.insert(route.source.clone());
    }

    let tasks = sources
        .into_iter()
        .map(|source| {
            let target = if source.replace('\\', "/").ends_with("api.php") {
                "src/routes/api.rs"
            } else {
                "src/routes/web.rs"
            };
            PlanTask::new(
                "routes",
                format!("Port {}", source),
                Some(source.clone()),
                vec![target.to_string()],
                vec![],
                "medium",
                "low",
            )
        })
        .collect::<Vec<_>>();

    PlanPhase {
        name: PHASE_NAMES[index].0.to_string(),
        weight: PHASE_NAMES[index].1,
        tasks: ensure_tasks(tasks, "routes", "Confirm no route files require conversion"),
    }
}

fn auth_phase(analysis: &ProjectAnalysis, index: usize) -> PlanPhase {
    let has_auth = analysis.routes.iter().any(|route| {
        route
            .middleware
            .iter()
            .any(|middleware| middleware == "auth" || middleware.starts_with("auth:"))
    }) || analysis
        .scan
        .categories
        .iter()
        .any(|category| category.category == "policies");

    let tasks = if has_auth {
        vec![PlanTask::new(
            "auth",
            "Port authentication, guards and policies".to_string(),
            None,
            vec!["src/http/middleware/".into()],
            vec![],
            "high",
            "high",
        )]
    } else {
        Vec::new()
    };

    PlanPhase {
        name: PHASE_NAMES[index].0.to_string(),
        weight: PHASE_NAMES[index].1,
        tasks: ensure_tasks(tasks, "auth", "Confirm no authentication work is required"),
    }
}

fn events_phase(analysis: &ProjectAnalysis, index: usize) -> PlanPhase {
    let count: usize = analysis
        .scan
        .categories
        .iter()
        .filter(|category| {
            matches!(
                category.category.as_str(),
                "events" | "listeners" | "notifications"
            )
        })
        .map(|category| category.count)
        .sum();

    let tasks = if count > 0 {
        vec![PlanTask::new(
            "events",
            format!("Port {count} events, listeners and notifications"),
            None,
            vec![],
            vec![],
            "medium",
            "medium",
        )]
    } else {
        Vec::new()
    };

    PlanPhase {
        name: PHASE_NAMES[index].0.to_string(),
        weight: PHASE_NAMES[index].1,
        tasks: ensure_tasks(tasks, "events", "Confirm no events require conversion"),
    }
}

fn code_risk_phase(
    analysis: &ProjectAnalysis,
    index: usize,
    risk_id: &str,
    title: &str,
) -> PlanPhase {
    let files = analysis
        .risks
        .iter()
        .find(|risk| risk.id == risk_id)
        .map(|risk| risk.files.clone())
        .unwrap_or_default();

    let tasks = if files.is_empty() {
        Vec::new()
    } else {
        vec![PlanTask::new(
            "review",
            format!("{title} ({} files)", files.len()),
            None,
            vec![],
            vec![],
            "medium",
            "medium",
        )]
    };

    PlanPhase {
        name: PHASE_NAMES[index].0.to_string(),
        weight: PHASE_NAMES[index].1,
        tasks: ensure_tasks(tasks, "review", "Confirm this phase is not needed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("app/Models")).expect("dirs");
        std::fs::create_dir_all(dir.path().join("app/Http/Requests")).expect("dirs");
        std::fs::create_dir_all(dir.path().join("routes")).expect("dirs");
        std::fs::create_dir_all(dir.path().join("database/migrations")).expect("dirs");

        std::fs::write(
            dir.path().join("composer.json"),
            r#"{ "name": "acme/blog", "require": { "php": "^8.2", "laravel/framework": "^11.0" } }"#,
        )
        .expect("composer");
        std::fs::write(
            dir.path().join("routes/api.php"),
            "<?php\nRoute::get('/posts/{post}', [PostController::class, 'show']);\nRoute::post('/posts', [PostController::class, 'store']);\n",
        )
        .expect("routes");
        std::fs::write(
            dir.path().join("app/Models/Post.php"),
            "<?php\nnamespace App\\Models;\nclass Post extends Model { public function user() { return $this->belongsTo(User::class); } }\n",
        )
        .expect("model");
        std::fs::write(
            dir.path().join("app/Http/Requests/StorePostRequest.php"),
            "<?php\nnamespace App\\Http\\Requests;\nclass StorePostRequest extends FormRequest { public function rules(): array { return ['title' => 'required|string']; } }\n",
        )
        .expect("request");
        std::fs::write(
            dir.path().join("database/migrations/create_posts.php"),
            "<?php\nSchema::create('posts', function ($table) { $table->id(); $table->string('title'); });\n",
        )
        .expect("migration");
        dir
    }

    #[test]
    fn builds_sixteen_weighted_phases_with_tasks() {
        let dir = fixture();
        let analysis = forge_laravel::analyze(dir.path(), true).expect("analysis");
        let plan = build_plan(&analysis);

        assert_eq!(plan.phases.len(), 16);
        let weight: f64 = plan.phases.iter().map(|phase| phase.weight).sum();
        assert!((weight - 100.0).abs() < f64::EPSILON);
        assert!(plan.total_tasks >= 16);
        assert!(plan.phases.iter().any(|phase| {
            phase
                .tasks
                .iter()
                .any(|task| task.title.contains("Post model"))
        }));

        let mut ids = std::collections::BTreeSet::new();
        for phase in &plan.phases {
            for task in &phase.tasks {
                assert!(ids.insert(task.id.clone()), "task ids must be unique");
            }
        }
    }

    #[test]
    fn relationships_depend_on_the_model_task() {
        let dir = fixture();
        let analysis = forge_laravel::analyze(dir.path(), true).expect("analysis");
        let plan = build_plan(&analysis);

        let model_task = plan
            .phases
            .iter()
            .flat_map(|phase| &phase.tasks)
            .find(|task| task.kind == "model")
            .expect("model task");
        let relation_task = plan
            .phases
            .iter()
            .flat_map(|phase| &phase.tasks)
            .find(|task| task.kind == "relation")
            .expect("relation task");

        assert_eq!(relation_task.depends_on, vec![model_task.id.clone()]);
    }
}
