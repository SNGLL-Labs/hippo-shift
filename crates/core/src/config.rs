/// Defaults applied on first launch. Everything here is editable from Settings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AppConfig {
    pub budget_usd: f64,
    pub max_task_attempts: u32,
    pub excluded_paths: Vec<String>,
    pub allowed_commands: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            budget_usd: 5.0,
            max_task_attempts: 2,
            excluded_paths: vec![
                ".env".to_string(),
                ".env.*".to_string(),
                "*.pem".to_string(),
                "*.key".to_string(),
                "*.p12".to_string(),
                "vendor/**".to_string(),
                "node_modules/**".to_string(),
                "storage/**".to_string(),
                ".git/**".to_string(),
            ],
            allowed_commands: vec![
                "php".to_string(),
                "composer".to_string(),
                "laravel".to_string(),
                "git".to_string(),
                "cargo".to_string(),
                "rustc".to_string(),
                "node".to_string(),
                "npm".to_string(),
                "pnpm".to_string(),
                "flutter".to_string(),
                "psql".to_string(),
                "pg_dump".to_string(),
                "pg_restore".to_string(),
                "pg_isready".to_string(),
                "mysql".to_string(),
                "mysqldump".to_string(),
                "mysqladmin".to_string(),
            ],
        }
    }
}
