//! Surveillance du fichier par scrutation : taille et date d'abord, puis
//! empreinte du contenu. Un contenu n'est rendu qu'après deux lectures
//! identiques (un fichier à moitié écrit ne supprime rien), et jamais
//! quand c'est la propre écriture du serveur. Sans crate : fiable sur un
//! volume Docker et avec les éditeurs qui remplacent le fichier.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use super::write::read_optional;

/// Empreinte SHA-256 d'un contenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fingerprint([u8; 32]);

impl Fingerprint {
    fn of(text: &str) -> Self {
        Self(Sha256::digest(text.as_bytes()).into())
    }
}

/// Ce que montre le disque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// Pas de fichier.
    Missing,
    /// Un contenu.
    Content(Fingerprint),
}

/// Taille et date de modification, lues sans ouvrir le fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Probe {
    Missing,
    Present { len: u64, modified: SystemTime },
}

/// Ce qu'une scrutation a trouvé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    /// Rien de nouveau, ou un contenu pas encore stable.
    Quiet,
    /// Nouveau contenu, identique sur deux lectures.
    Changed(String),
    /// Le fichier a disparu, sur deux lectures.
    Missing,
}

/// Règle des deux lectures identiques.
#[derive(Debug, Default)]
struct Stability {
    accepted: Option<Seen>,
    candidate: Option<Seen>,
}

impl Stability {
    /// Vrai si `seen` est nouveau et vu pour la deuxième fois de suite.
    fn observe(&mut self, seen: Seen) -> bool {
        if self.accepted == Some(seen) {
            self.candidate = None;
            return false;
        }
        if self.candidate == Some(seen) {
            self.accepted = Some(seen);
            self.candidate = None;
            return true;
        }
        self.candidate = Some(seen);
        false
    }

    /// `seen` est connu : il ne sera pas rendu.
    fn accept(&mut self, seen: Seen) {
        self.accepted = Some(seen);
        self.candidate = None;
    }

    /// Aucun contenu en attente d'une seconde lecture.
    fn settled(&self) -> bool {
        self.candidate.is_none()
    }
}

/// Surveillance d'un fichier.
#[derive(Debug)]
pub(crate) struct Watcher {
    path: PathBuf,
    probe: Option<Probe>,
    stability: Stability,
}

impl Watcher {
    /// Surveille `path`, dont le contenu `known` est déjà traité.
    pub(crate) fn new(path: PathBuf, known: &str) -> Self {
        let mut watcher = Self {
            path,
            probe: None,
            stability: Stability::default(),
        };
        watcher.accept_own(known);
        watcher
    }

    /// Le serveur vient d'écrire `text` : ce contenu ne sera pas rendu.
    pub(crate) fn accept_own(&mut self, text: &str) {
        self.stability.accept(Seen::Content(Fingerprint::of(text)));
        self.probe = None;
    }

    /// Une scrutation, hors des tâches Tokio. Une erreur de `JoinError`
    /// (runtime arrêté) ne rend pas la surveillance.
    pub(crate) async fn poll(
        mut self,
    ) -> Result<(Self, std::io::Result<Event>), tokio::task::JoinError> {
        tokio::task::spawn_blocking(move || {
            let event = self.poll_blocking();
            (self, event)
        })
        .await
    }

    fn poll_blocking(&mut self) -> std::io::Result<Event> {
        let probe = probe(&self.path)?;
        if self.probe == Some(probe) && self.stability.settled() {
            return Ok(Event::Quiet);
        }
        self.probe = Some(probe);
        let text = match probe {
            Probe::Missing => None,
            Probe::Present { .. } => read_optional(&self.path)?,
        };
        let seen = text
            .as_deref()
            .map_or(Seen::Missing, |text| Seen::Content(Fingerprint::of(text)));
        if !self.stability.observe(seen) {
            return Ok(Event::Quiet);
        }
        Ok(text.map_or(Event::Missing, Event::Changed))
    }
}

fn probe(path: &std::path::Path) -> std::io::Result<Probe> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(Probe::Present {
            len: metadata.len(),
            modified: metadata.modified()?,
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Probe::Missing),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(text: &str) -> Seen {
        Seen::Content(Fingerprint::of(text))
    }

    #[test]
    fn a_content_is_reported_after_two_identical_reads_only() {
        let mut stability = Stability::default();
        stability.accept(content("a"));
        assert!(!stability.observe(content("a")));
        assert!(!stability.observe(content("ab")), "à moitié écrit");
        assert!(!stability.observe(content("abc")), "toujours en cours");
        assert!(stability.observe(content("abc")), "stable");
        assert!(!stability.observe(content("abc")), "déjà rendu");
    }

    #[test]
    fn the_servers_own_write_is_not_reported() {
        let mut stability = Stability::default();
        stability.accept(content("écrit par le serveur"));
        assert!(!stability.observe(content("écrit par le serveur")));
        assert!(!stability.observe(content("écrit par le serveur")));
        assert!(stability.settled());
    }

    #[test]
    fn a_missing_file_is_reported_after_two_reads() {
        let mut stability = Stability::default();
        stability.accept(content("a"));
        assert!(!stability.observe(Seen::Missing), "éditeur qui remplace");
        assert!(!stability.observe(content("a")));
        assert!(!stability.observe(Seen::Missing));
        assert!(stability.observe(Seen::Missing));
    }

    #[test]
    fn the_watcher_reads_a_real_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        std::fs::write(&path, "a").unwrap();
        let mut watcher = Watcher::new(path.clone(), "a");
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        std::fs::write(&path, "b").unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Changed("b".into()));
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        watcher.accept_own("c");
        std::fs::write(&path, "c").unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Missing);
    }
}
