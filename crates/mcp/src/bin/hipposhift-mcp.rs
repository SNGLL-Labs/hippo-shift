#[tokio::main]
async fn main() {
    if let Err(error) = forge_mcp::run_stdio().await {
        eprintln!("hipposhift-mcp: {error}");
        std::process::exit(1);
    }
}
