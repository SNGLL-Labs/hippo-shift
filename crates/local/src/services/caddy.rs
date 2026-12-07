use std::path::{Path, PathBuf};

use forge_core::Result;

use crate::supervisor::ProcessSpec;

/// Writes a minimal, real Caddyfile. Domain routing is added by the Domains
/// phase; this file already serves a loopback endpoint and exposes admin.
pub fn write_config(data_dir: &Path, port: u16, admin_port: u16) -> Result<PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join("Caddyfile");
    let config = format!(
        "{{\n  admin 127.0.0.1:{admin_port}\n  auto_https off\n}}\n\nhttp://127.0.0.1:{port} {{\n  respond \"Hippo Shift Studio Local\" 200\n}}\n"
    );
    std::fs::write(&path, config)?;
    Ok(path)
}

pub fn process_spec(binary: &Path, config: &Path, data_dir: &Path, log: PathBuf) -> ProcessSpec {
    let home = data_dir.to_string_lossy().to_string();
    #[allow(unused_mut)]
    let mut env = vec![
        ("XDG_CONFIG_HOME".to_string(), home.clone()),
        ("XDG_DATA_HOME".to_string(), home.clone()),
    ];
    #[cfg(windows)]
    {
        // Caddy uses os.UserConfigDir on Windows, which reads APPDATA.
        env.push(("APPDATA".into(), home.clone()));
        env.push(("LOCALAPPDATA".into(), home));
    }
    ProcessSpec {
        program: binary.to_path_buf(),
        args: vec![
            "run".into(),
            "--config".into(),
            config.to_string_lossy().to_string(),
            "--adapter".into(),
            "caddyfile".into(),
        ],
        env,
        cwd: Some(data_dir.to_path_buf()),
        log_path: log,
        auto_restart: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_loopback_config() {
        let dir = tempfile::tempdir().expect("temp");
        let path = write_config(dir.path(), 8080, 8081).expect("config");
        let text = std::fs::read_to_string(path).expect("read");
        assert!(text.contains("admin 127.0.0.1:8081"));
        assert!(text.contains("http://127.0.0.1:8080"));
        assert!(text.contains("respond"));
    }
}
