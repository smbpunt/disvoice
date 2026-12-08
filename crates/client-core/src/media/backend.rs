//! Ce que le système fournit à l'interface du partage (F117, F129) : la
//! disponibilité du partage, le choix de la source et les codecs. Deux
//! petits traits définis ici, côté consommateur : [`SourcePicker`] et
//! [`VideoCodecs`], implémentés par `crates/platform` (macOS, Windows,
//! « indisponible » ailleurs) et par les faux de test. Le client les passe
//! au lancement de l'application (`app::ShareBackend`).

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::traits::{ScreenSource, ShareAudioSource, VideoDecoder, VideoEncoder};

/// Le partage d'écran est-il possible sur ce système ? (F129)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareSupport {
    /// Partager est possible : le bouton « Partager » est proposé.
    Available,
    /// Partager est impossible : le bouton est signalé indisponible.
    /// Regarder reste possible si un décodeur existe.
    Unavailable(UnavailableReason),
}

/// Pourquoi le partage est indisponible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    /// Le système est trop ancien ; `minimum` est la première version qui
    /// convient, telle qu'on l'affiche (par exemple « macOS 14 »).
    SystemTooOld {
        /// Version minimale, en clair.
        minimum: &'static str,
    },
    /// Ce système n'a pas d'implémentation (Linux en V1.2).
    NotSupported,
    /// Un composant du système manque ; `component` dit lequel, tel qu'on
    /// l'affiche (Media Foundation, absente des éditions N de Windows sans
    /// le Media Feature Pack).
    MissingComponent {
        /// Composant manquant, en clair.
        component: &'static str,
    },
}

impl std::fmt::Display for UnavailableReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SystemTooOld { minimum } => write!(formatter, "il faut {minimum} ou plus"),
            Self::NotSupported => formatter.write_str("non pris en charge sur ce système"),
            Self::MissingComponent { component } => {
                write!(formatter, "composant du système manquant : {component}")
            }
        }
    }
}

/// Source choisie : l'image, et le son s'il peut être capturé (F122).
pub struct PickedShare {
    /// Écran ou fenêtre choisi.
    pub video: Box<dyn ScreenSource>,
    /// Son de l'écran (sans Disvoice) ou de l'application de la fenêtre ;
    /// `None` : le partage part sans son.
    pub audio: Option<Box<dyn ShareAudioSource>>,
}

impl std::fmt::Debug for PickedShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PickedShare")
            .field("video", &self.video.kind())
            .field("audio", &self.audio.is_some())
            .finish()
    }
}

/// Échec du choix d'une source.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PickError {
    /// L'utilisateur a fermé le sélecteur sans rien choisir.
    #[error("aucune source choisie")]
    Cancelled,
    /// Partager est impossible sur ce système.
    #[error("partage indisponible : {0}")]
    Unavailable(UnavailableReason),
    /// Le système a refusé ou échoué (autorisation, source disparue…).
    #[error("{0}")]
    Failed(String),
}

/// Identifiant d'une source listée, propre à une liste : choisir une source
/// d'une liste remplacée depuis échoue au lieu d'en ouvrir une autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceKey(pub u64);

/// Source proposée par le sélecteur dessiné par le client (Windows) :
/// l'implémentation garde de quoi l'ouvrir, la liste ne porte que de quoi
/// l'afficher et la désigner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceOption {
    /// De quoi la désigner à [`SourcePicker::pick`].
    pub key: SourceKey,
    /// Écran entier ou fenêtre.
    pub kind: ShareSource,
    /// Nom de l'écran ou titre de la fenêtre.
    pub title: SourceTitle,
    /// Exécutable de la fenêtre, s'il est connu.
    pub process: Option<String>,
    /// Fenêtre réduite : sa capture ne montre rien tant qu'elle n'est pas
    /// restaurée.
    pub minimized: bool,
}

/// Nom d'une source du sélecteur. Un écran est décrit par des données, et
/// son libellé se forme dans la langue affichée (F187) ; une fenêtre garde
/// le titre que lui donne le système.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceTitle {
    /// Écran entier.
    Screen(ScreenName),
    /// Fenêtre, avec son titre.
    Window(String),
}

/// Ce qui nomme un écran dans le sélecteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenName {
    /// Rang dans la liste : 1 pour le principal, puis de gauche à droite.
    pub rank: usize,
    /// Écran principal du système.
    pub primary: bool,
    /// Largeur, en pixels.
    pub width: u32,
    /// Hauteur, en pixels.
    pub height: u32,
}

/// Rappel du choix d'une source, appelé une fois, depuis n'importe quel fil.
pub type PickDone = Box<dyn FnOnce(Result<PickedShare, PickError>) + Send>;

/// Disponibilité du partage et choix de la source (F117, F129).
pub trait SourcePicker: Send + Sync {
    /// Partager est-il possible ici ?
    fn support(&self) -> ShareSupport;

    /// Sources à montrer dans le sélecteur du client, ou `None` si le
    /// système a son propre sélecteur (macOS). Peut bloquer : appelée hors
    /// des tâches Tokio.
    fn sources(&self) -> Option<Vec<SourceOption>>;

    /// Ouvre la source `choice` (une clé de la dernière liste rendue par
    /// [`Self::sources`], sinon échec) ou, avec `None`, le sélecteur du
    /// système ; `done` reçoit le résultat, une fois. Peut bloquer :
    /// appelée hors des tâches Tokio.
    fn pick(&self, choice: Option<SourceKey>, done: PickDone);
}

/// Codecs H.264 du système (F117, F120). Peuvent bloquer à la création :
/// appelés hors des tâches Tokio.
pub trait VideoCodecs: Send + Sync {
    /// Encodeur d'un partage émis.
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError>;

    /// Décodeur d'un partage regardé.
    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unavailable_reason_reads_as_a_sentence() {
        let too_old = UnavailableReason::SystemTooOld {
            minimum: "macOS 14",
        };
        assert_eq!(too_old.to_string(), "il faut macOS 14 ou plus");
        assert_eq!(
            UnavailableReason::NotSupported.to_string(),
            "non pris en charge sur ce système"
        );
        let missing = UnavailableReason::MissingComponent {
            component: "Media Foundation",
        };
        assert_eq!(
            PickError::Unavailable(missing).to_string(),
            "partage indisponible : composant du système manquant : Media Foundation"
        );
    }
}
