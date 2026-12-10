//! What "About" shows (F147) and what the summary of the log export
//! reuses (F148): version, commit and build date, license,
//! repository, system, its version and the architecture. The client gives them at
//! launch ([`super::AppConfig`]): the commit and the date come from its
//! `build.rs`, the system version from `disvoice-platform`.

/// Name displayed at the top of "About".
pub(crate) const NAME: &str = "Disvoice";

/// License of the client (F147).
pub(crate) const LICENSE: &str = "AGPL-3.0-or-later";

/// Source code repository, opened in the browser (F147).
pub(crate) const REPOSITORY: &str = "https://github.com/smbpunt/disvoice";

/// Build of the client (F147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    /// Version (« 0.3.0-beta.1 »).
    pub version: String,
    /// Short commit, 7 characters, or "unknown" outside a git repository.
    pub commit: String,
    /// UTC date and time of the build.
    pub built_at: String,
}

impl Default for BuildInfo {
    /// Version of this library, commit and date unknown (tests).
    fn default() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit: "inconnu".to_owned(),
            built_at: "inconnu".to_owned(),
        }
    }
}

/// System the client runs on (F147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    /// Name of the system ("macOS", "Windows").
    pub name: String,
    /// Its version, if the system gives it.
    pub version: Option<String>,
    /// Processor architecture ("aarch64", "x86_64").
    pub arch: String,
}

impl SystemInfo {
    /// This system, with its version read by the caller.
    pub fn current(version: Option<String>) -> Self {
        Self {
            name: system_name(std::env::consts::OS),
            version,
            arch: std::env::consts::ARCH.to_owned(),
        }
    }

    /// One line: system, version, architecture.
    pub(crate) fn label(&self) -> String {
        match &self.version {
            Some(version) => format!("{} {version} · {}", self.name, self.arch),
            None => format!("{} · {}", self.name, self.arch),
        }
    }
}

impl Default for SystemInfo {
    /// This system, without its version (tests).
    fn default() -> Self {
        Self::current(None)
    }
}

/// Build and system, given at launch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AboutInfo {
    /// Build of the client.
    pub build: BuildInfo,
    /// System.
    pub system: SystemInfo,
}

/// Readable name of a system from `std::env::consts::OS`.
fn system_name(os: &str) -> String {
    match os {
        "macos" => "macOS".to_owned(),
        "windows" => "Windows".to_owned(),
        "linux" => "Linux".to_owned(),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F147: the system is displayed by its usual name, with its version
    /// when known, then the architecture.
    #[test]
    fn the_system_line_names_the_system_its_version_and_architecture() {
        assert_eq!(system_name("macos"), "macOS");
        assert_eq!(system_name("windows"), "Windows");
        assert_eq!(system_name("freebsd"), "freebsd");
        let system = SystemInfo {
            name: "macOS".to_owned(),
            version: Some("15.2".to_owned()),
            arch: "aarch64".to_owned(),
        };
        assert_eq!(system.label(), "macOS 15.2 · aarch64");
        let unknown = SystemInfo {
            version: None,
            ..system
        };
        assert_eq!(unknown.label(), "macOS · aarch64");
        assert_eq!(SystemInfo::default().arch, std::env::consts::ARCH);
    }
}
