use std::sync::Arc;

use forge_local::Supervisor;
use forge_platform::AppPaths;
use forge_storage::Db;

use crate::mcp::McpHost;

pub struct AppState {
    pub db: Db,
    pub paths: AppPaths,
    pub supervisor: Arc<Supervisor>,
    pub mcp: Arc<McpHost>,
    pub power: Arc<crate::power::PowerManager>,
}

impl AppState {
    pub fn new(
        db: Db,
        paths: AppPaths,
        supervisor: Arc<Supervisor>,
        mcp: Arc<McpHost>,
        power: Arc<crate::power::PowerManager>,
    ) -> Self {
        Self {
            db,
            paths,
            supervisor,
            mcp,
            power,
        }
    }
}
