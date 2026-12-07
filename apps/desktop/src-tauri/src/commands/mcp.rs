use crate::{mcp::McpStatus, state::AppState};

#[tauri::command]
pub fn mcp_status(state: tauri::State<'_, AppState>) -> McpStatus {
    state.mcp.status.clone()
}
