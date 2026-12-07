pub fn fail(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn scope_hash(scope_json: &str) -> String {
    forge_platform::fsx::sha256_bytes(scope_json.as_bytes())
}

/// Confirms that the named approval is approved and covers exactly this scope.
pub async fn require_approval(
    db: &forge_storage::Db,
    approval_id: &str,
    scope_json: &str,
) -> Result<(), String> {
    let expected = scope_hash(scope_json);
    let approval = db
        .approval_get(approval_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| format!("approval {approval_id} was not found"))?;

    if approval.state != "approved" {
        return Err(format!(
            "approval {approval_id} is {}, not approved",
            approval.state
        ));
    }
    if approval.scope_hash != expected {
        return Err("the approval was granted for a different action".to_string());
    }
    Ok(())
}

pub const KEYRING_SERVICE: &str = "hipposhift";

pub fn keyring_entry_for(service: &str, account: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(service, account).map_err(fail)
}

pub fn keyring_entry(provider_id: &str) -> Result<keyring::Entry, String> {
    keyring_entry_for(KEYRING_SERVICE, provider_id)
}

pub fn read_secret_for(service: &str, account: &str) -> Option<String> {
    keyring_entry_for(service, account)
        .ok()?
        .get_password()
        .ok()
        .filter(|value| !value.trim().is_empty())
}

pub fn delete_secret_for(service: &str, account: &str) {
    if let Ok(entry) = keyring_entry_for(service, account) {
        let _ = entry.delete_credential();
    }
}

fn secret_file(account: &str) -> Option<std::path::PathBuf> {
    let paths = forge_platform::AppPaths::resolve().ok()?;
    Some(paths.data_dir.join("secrets").join(account))
}

pub fn store_secret(account: &str, value: &str) -> Result<(), String> {
    if let Ok(entry) = keyring_entry(account) {
        let _ = entry.set_password(value);
    }
    let path =
        secret_file(account).ok_or_else(|| "cannot resolve the secret folder".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    forge_platform::fsx::atomic_write(&path, value.as_bytes()).map_err(fail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn read_secret(provider_id: &str) -> Option<String> {
    if let Some(value) = keyring_entry(provider_id)
        .ok()
        .and_then(|entry| entry.get_password().ok())
        .filter(|value| !value.trim().is_empty())
    {
        return Some(value);
    }
    let path = secret_file(provider_id)?;
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn delete_secret(provider_id: &str) {
    if let Ok(entry) = keyring_entry(provider_id) {
        let _ = entry.delete_credential();
    }
    if let Some(path) = secret_file(provider_id) {
        let _ = std::fs::remove_file(path);
    }
}

pub fn command(
    program: String,
    args: Vec<String>,
    cwd: Option<&std::path::Path>,
) -> forge_platform::CommandSpec {
    let mut spec = forge_platform::CommandSpec::new(program).timeout(900);
    for argument in args {
        spec = spec.arg(argument);
    }
    if let Some(directory) = cwd {
        spec = spec.cwd(directory);
    }
    spec
}
