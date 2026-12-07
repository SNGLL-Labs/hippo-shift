use crate::spec::ToolSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

pub fn current_platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Linux
    }
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Windows => "windows",
            Platform::MacOs => "macos",
            Platform::Linux => "linux",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallMethod {
    Winget { id: &'static str },
    Brew { package: &'static str },
    Apt { package: &'static str },
    Dnf { package: &'static str },
    Pacman { package: &'static str },
    Manual { instructions: &'static str },
}

impl InstallMethod {
    pub fn label(&self) -> &'static str {
        match self {
            InstallMethod::Winget { .. } => "winget",
            InstallMethod::Brew { .. } => "brew",
            InstallMethod::Apt { .. } => "apt-get",
            InstallMethod::Dnf { .. } => "dnf",
            InstallMethod::Pacman { .. } => "pacman",
            InstallMethod::Manual { .. } => "manual",
        }
    }

    /// Returns `(program, argv, requires_privileges)`. `None` means there is no
    /// safe automated method and the UI must show instructions instead.
    pub fn command(&self) -> Option<(String, Vec<String>, bool)> {
        match self {
            InstallMethod::Winget { id } => Some((
                "winget".to_string(),
                vec![
                    "install".to_string(),
                    "--id".to_string(),
                    (*id).to_string(),
                    "-e".to_string(),
                    "--accept-package-agreements".to_string(),
                    "--accept-source-agreements".to_string(),
                ],
                false,
            )),
            InstallMethod::Brew { package } => Some((
                "brew".to_string(),
                vec!["install".to_string(), (*package).to_string()],
                false,
            )),
            InstallMethod::Apt { package } => Some((
                "apt-get".to_string(),
                vec![
                    "install".to_string(),
                    "-y".to_string(),
                    (*package).to_string(),
                ],
                true,
            )),
            InstallMethod::Dnf { package } => Some((
                "dnf".to_string(),
                vec![
                    "install".to_string(),
                    "-y".to_string(),
                    (*package).to_string(),
                ],
                true,
            )),
            InstallMethod::Pacman { package } => Some((
                "pacman".to_string(),
                vec![
                    "-S".to_string(),
                    "--noconfirm".to_string(),
                    (*package).to_string(),
                ],
                true,
            )),
            InstallMethod::Manual { .. } => None,
        }
    }

    pub fn instructions(&self) -> String {
        match self {
            InstallMethod::Manual { instructions } => (*instructions).to_string(),
            InstallMethod::Winget { id } => {
                format!(
                    "winget install --id {id} -e --accept-package-agreements --accept-source-agreements"
                )
            }
            InstallMethod::Brew { package } => format!("brew install {package}"),
            InstallMethod::Apt { package } => format!(
                "sudo apt-get install -y {package} (Debian/Ubuntu). On Fedora use dnf, on Arch use pacman."
            ),
            InstallMethod::Dnf { package } => format!("sudo dnf install -y {package}"),
            InstallMethod::Pacman { package } => format!("sudo pacman -S --noconfirm {package}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallSpec {
    pub windows: InstallMethod,
    pub macos: InstallMethod,
    pub linux: InstallMethod,
}

impl InstallSpec {
    pub fn windows(id: &'static str) -> Self {
        Self {
            windows: InstallMethod::Winget { id },
            macos: InstallMethod::Manual {
                instructions: "Install the official package for this tool.",
            },
            linux: InstallMethod::Manual {
                instructions: "Install the official package for this tool with your distribution package manager.",
            },
        }
    }

    pub fn macos(mut self, package: &'static str) -> Self {
        self.macos = InstallMethod::Brew { package };
        self
    }

    pub fn linux(mut self, package: &'static str) -> Self {
        self.linux = InstallMethod::Apt { package };
        self
    }

    pub fn manual(instructions: &'static str) -> Self {
        Self {
            windows: InstallMethod::Manual { instructions },
            macos: InstallMethod::Manual { instructions },
            linux: InstallMethod::Manual { instructions },
        }
    }

    pub fn method(&self, platform: Platform) -> &InstallMethod {
        match platform {
            Platform::Windows => &self.windows,
            Platform::MacOs => &self.macos,
            Platform::Linux => &self.linux,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InstallPlan {
    pub tool: String,
    pub method: String,
    pub program: Option<String>,
    pub argv: Vec<String>,
    pub requires_privileges: bool,
    pub instructions: String,
}

pub fn install_plan(spec: &ToolSpec) -> InstallPlan {
    let method = spec.install.method(current_platform());
    let command = method.command();
    let (program, argv, requires_privileges) = match command {
        Some((program, argv, privileges)) => (Some(program), argv, privileges),
        None => (None, Vec::new(), false),
    };
    InstallPlan {
        tool: spec.id.as_str().to_string(),
        method: method.label().to_string(),
        program,
        argv,
        requires_privileges,
        instructions: method.instructions(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::ToolId;

    fn spec_for(id: ToolId) -> &'static ToolSpec {
        crate::spec::registry()
            .iter()
            .find(|spec| spec.id == id)
            .expect("registered tool")
    }

    #[test]
    fn privileged_package_managers_are_flagged() {
        let method = InstallMethod::Apt { package: "git" };
        let (_, _, privileges) = method.command().expect("command");
        assert!(privileges);
        assert_eq!(method.label(), "apt-get");
    }

    #[test]
    fn manual_methods_have_no_command() {
        let method = InstallMethod::Manual {
            instructions: "do it yourself",
        };
        assert!(method.command().is_none());
    }

    #[test]
    fn plans_name_the_platform_package_manager() {
        let plan = install_plan(spec_for(ToolId::Git));
        let expected = match current_platform() {
            Platform::Windows => "winget",
            Platform::MacOs => "brew",
            Platform::Linux => "apt-get",
        };
        assert_eq!(plan.method, expected);
        assert_eq!(plan.tool, "git");
    }
}
