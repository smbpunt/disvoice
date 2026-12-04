//! Le partage du système aux contrats de `client-core` ([`SourcePicker`],
//! [`VideoCodecs`]) : ce que le client donne à l'application au lancement.
//! macOS : sélecteur du système ; Windows : liste dessinée par le client
//! ([`sources`](super::sources), puis [`open`](super::open)) ; ailleurs :
//! indisponible.

use disvoice_client_core::media::{
    MediaError, PickDone, ShareSupport, SourceKey, SourceOption, SourcePicker, VideoCodecs,
    VideoDecoder, VideoEncoder,
};

use super::PickedShare;
use super::ShareError;

/// Partage d'écran du système.
#[derive(Default)]
pub struct SystemShare {
    /// Sources de la dernière liste rendue, avec leur clé (Windows).
    #[cfg(windows)]
    listed: std::sync::Mutex<Vec<(SourceKey, super::SourceChoice)>>,
    /// Prochaine clé : jamais deux fois la même, d'une liste à l'autre.
    #[cfg(windows)]
    next_key: std::sync::atomic::AtomicU64,
}

impl SystemShare {
    /// Partage du système, sans liste encore rendue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ouvre la source de cette clé dans la dernière liste (Windows) ; une
    /// clé d'une liste remplacée depuis est refusée.
    #[cfg(windows)]
    fn open_listed(&self, choice: Option<SourceKey>) -> Result<PickedShare, ShareError> {
        let chosen = {
            let listed = self
                .listed
                .lock()
                .map_err(|_| ShareError::System("liste des sources illisible".into()))?;
            listed
                .iter()
                .find(|(key, _)| Some(*key) == choice)
                .map(|(_, source)| source.clone())
        };
        let chosen = chosen.ok_or_else(|| {
            ShareError::System("la liste des sources a changé, rouvrez le sélecteur".into())
        })?;
        super::open(&chosen)
    }
}

impl SourcePicker for SystemShare {
    fn support(&self) -> ShareSupport {
        super::support()
    }

    #[cfg(windows)]
    fn sources(&self) -> Option<Vec<SourceOption>> {
        use std::sync::atomic::Ordering;
        let entries = super::sources();
        let keyed: Vec<(SourceKey, super::SourceEntry)> = entries
            .into_iter()
            .map(|entry| {
                (
                    SourceKey(self.next_key.fetch_add(1, Ordering::Relaxed)),
                    entry,
                )
            })
            .collect();
        let options = keyed
            .iter()
            .map(|(key, entry)| SourceOption {
                key: *key,
                kind: entry.kind,
                title: entry.title.clone(),
                process: entry.process.clone(),
                minimized: entry.minimized,
            })
            .collect();
        match self.listed.lock() {
            Ok(mut listed) => {
                *listed = keyed
                    .into_iter()
                    .map(|(key, entry)| (key, entry.choice))
                    .collect();
            }
            Err(_) => tracing::warn!("liste des sources non retenue"),
        }
        Some(options)
    }

    #[cfg(not(windows))]
    fn sources(&self) -> Option<Vec<SourceOption>> {
        None
    }

    fn pick(&self, choice: Option<SourceKey>, done: PickDone) {
        let done = move |result: Result<PickedShare, ShareError>| done(result.map_err(Into::into));
        #[cfg(windows)]
        done(self.open_listed(choice));
        #[cfg(not(windows))]
        {
            let _ = choice;
            super::pick(Box::new(done));
        }
    }
}

impl VideoCodecs for SystemShare {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        super::video_encoder().map_err(Into::into)
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        super::video_decoder().map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use disvoice_client_core::media::PickError;

    use super::*;

    /// Hors Windows, le client n'a pas de liste à dessiner ; un choix
    /// rend toujours une réponse, une fois.
    #[test]
    #[cfg(not(windows))]
    fn the_system_picker_is_used_outside_windows() {
        use std::sync::mpsc;
        use std::time::Duration;

        let system = SystemShare::new();
        assert_eq!(system.sources(), None);
        if system.support() != ShareSupport::Available {
            let (sent, received) = mpsc::channel();
            system.pick(None, Box::new(move |result| drop(sent.send(result.err()))));
            let error = received.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(error, Some(PickError::Unavailable(_))));
        }
    }

    #[test]
    fn errors_keep_their_meaning() {
        let cancelled: PickError = ShareError::Cancelled.into();
        assert_eq!(cancelled, PickError::Cancelled);
        let failed: PickError = ShareError::System("refusé".into()).into();
        assert_eq!(failed, PickError::Failed("refusé".into()));
    }
}
