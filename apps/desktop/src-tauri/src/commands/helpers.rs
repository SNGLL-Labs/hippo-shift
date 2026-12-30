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

static SECRET_STORE_AVAILABLE: std::sync::OnceLock<()> = std::sync::OnceLock::new();

pub fn secret_store_available() -> bool {
    if SECRET_STORE_AVAILABLE.get().is_some() {
        return true;
    }
    let available = match keyring_entry("hippo-secret-probe") {
        Ok(entry) => matches!(entry.get_password(), Ok(_) | Err(keyring::Error::NoEntry)),
        Err(_) => false,
    };
    if available {
        let _ = SECRET_STORE_AVAILABLE.set(());
        true
    } else {
        // Do not cache failures: unlocking the keyring later should be seen
        // without restarting the app. Successful stores also prime the cache.
        false
    }
}

fn mark_secret_store_available() {
    let _ = SECRET_STORE_AVAILABLE.set(());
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

pub fn valid_secret_account(account: &str) -> bool {
    !account.is_empty()
        && account.len() <= 128
        && account
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

fn secret_file(account: &str) -> Option<std::path::PathBuf> {
    if !valid_secret_account(account) {
        return None;
    }
    let paths = forge_platform::AppPaths::resolve().ok()?;
    Some(paths.data_dir.join("secrets").join(account))
}

pub fn store_secret(account: &str, value: &str) -> Result<(), String> {
    if !valid_secret_account(account) {
        return Err("secret account is invalid".to_string());
    }
    let entry = keyring_entry(account)?;
    entry.set_password(value).map_err(fail)?;
    let verified = entry.get_password().map_err(fail)?;
    if verified != value {
        return Err("secret verification failed".to_string());
    }
    mark_secret_store_available();
    Ok(())
}

pub fn read_secret(provider_id: &str) -> Option<String> {
    if !valid_secret_account(provider_id) {
        return None;
    }
    if let Some(value) = keyring_entry(provider_id)
        .ok()
        .and_then(|entry| entry.get_password().ok())
        .filter(|value| !value.trim().is_empty())
    {
        return Some(value);
    }
    // One-time migration of the legacy plaintext fallback: import into the
    // keyring, verify by read-back, and only then remove the file. If the
    // keyring is unavailable we fail closed instead of returning plaintext.
    let path = secret_file(provider_id)?;
    let legacy = std::fs::read_to_string(&path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())?;
    store_secret(provider_id, &legacy).ok()?;
    let _ = std::fs::remove_file(path);
    Some(legacy)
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

#[cfg(test)]
mod tests {
    use super::valid_secret_account;

    #[test]
    fn secret_accounts_reject_path_traversal() {
        assert!(valid_secret_account("01ARZ3NDEKTSV4RRFFQ69G5FAV"));
        assert!(valid_secret_account("endpoint-1_test"));
        assert!(!valid_secret_account(""));
        assert!(!valid_secret_account("../outside"));
        assert!(!valid_secret_account("a/b"));
        assert!(!valid_secret_account("a\\b"));
        assert!(!valid_secret_account("a b"));
    }
}
