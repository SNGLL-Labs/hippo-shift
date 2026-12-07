#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|argument| argument == "--mcp-stdio") {
        if let Err(error) = tauri::async_runtime::block_on(forge_mcp::run_stdio()) {
            eprintln!("hipposhift-mcp: {error}");
            std::process::exit(1);
        }
        return;
    }
    laravel_forge_ai_lib::run()
}
