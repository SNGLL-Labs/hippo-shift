use std::path::Path;

use forge_plugins::PluginReport;

#[tauri::command]
pub fn plugins_scan(root: String) -> Result<PluginReport, String> {
    forge_plugins::discover(Path::new(&root)).map_err(|error| error.to_string())
}
