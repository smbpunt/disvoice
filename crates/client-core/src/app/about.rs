//! Ce que montre « À propos » (F147) et que reprend le résumé de l'export
//! des journaux (F148) : version, commit et date de construction, licence,
//! dépôt, système, sa version et l'architecture. Le client les donne au
//! lancement ([`super::AppConfig`]) : le commit et la date viennent de son
//! `build.rs`, la version du système de `disvoice-platform`.

/// Nom affiché en tête de « À propos ».
pub(crate) const NAME: &str = "Disvoice";

/// Licence du client (F147).
pub(crate) const LICENSE: &str = "AGPL-3.0-or-later";

/// Dépôt du code source, ouvert dans le navigateur (F147).
pub(crate) const REPOSITORY: &str = "https://github.com/smbpunt/disvoice";

/// Construction du client (F147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    /// Version (« 0.3.0-beta.1 »).
    pub version: String,
    /// Commit court, 7 caractères, ou « inconnu » hors d'un dépôt git.
    pub commit: String,
    /// Date et heure UTC de la construction.
    pub built_at: String,
}

impl Default for BuildInfo {
    /// Version de cette bibliothèque, commit et date inconnus (tests).
    fn default() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit: "inconnu".to_owned(),
            built_at: "inconnu".to_owned(),
        }
    }
}

/// Système sur lequel tourne le client (F147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    /// Nom du système (« macOS », « Windows »).
    pub name: String,
    /// Sa version, si le système la donne.
    pub version: Option<String>,
    /// Architecture du processeur (« aarch64 », « x86_64 »).
    pub arch: String,
}

impl SystemInfo {
    /// Ce système, avec sa version lue par l'appelant.
    pub fn current(version: Option<String>) -> Self {
        Self {
            name: system_name(std::env::consts::OS),
            version,
            arch: std::env::consts::ARCH.to_owned(),
        }
    }

    /// Une ligne : système, version, architecture.
    pub(crate) fn label(&self) -> String {
        match &self.version {
            Some(version) => format!("{} {version} · {}", self.name, self.arch),
            None => format!("{} · {}", self.name, self.arch),
        }
    }
}

impl Default for SystemInfo {
    /// Ce système, sans sa version (tests).
    fn default() -> Self {
        Self::current(None)
    }
}

/// Construction et système, donnés au lancement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AboutInfo {
    /// Construction du client.
    pub build: BuildInfo,
    /// Système.
    pub system: SystemInfo,
}

/// Nom lisible d'un système d'après `std::env::consts::OS`.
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

    /// F147 : le système s'affiche par son nom usuel, avec sa version
    /// quand elle est connue, puis l'architecture.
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
