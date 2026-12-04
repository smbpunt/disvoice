//! Partage d'écran à l'écran (F117–F125, F129) : bouton « Partager »,
//! indicateur permanent du partage émis, sélecteur de source, partages en
//! cours d'un canal vocal et partage regardé.

use disvoice_protocol::UserId;

use super::panel_types::SliderView;
use crate::servers::ServerId;

/// Partage d'écran, hors de la liste des canaux.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShareView {
    /// Bouton « Partager », dans le vocal seulement.
    pub button: Option<ShareButtonView>,
    /// Indicateur permanent tant qu'on partage, avec « Arrêter ».
    pub sending: Option<SendingView>,
    /// Sélecteur de source ouvert.
    pub picker: Option<PickerView>,
    /// Partage regardé.
    pub viewer: Option<ViewerView>,
}

/// Bouton « Partager » (F117, F129).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareButtonView {
    /// Cliquable : système capable, rien en cours.
    pub enabled: bool,
    /// Infobulle : l'action, ou pourquoi elle est impossible.
    pub hint: String,
}

/// Indicateur du partage émis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendingView {
    /// « Vous partagez une fenêtre », « Annonce du partage… ».
    pub label: String,
    /// L'image part.
    pub live: bool,
    /// Partage sans son, dit au partageur (F122).
    pub silent: Option<String>,
    /// Problème en cours, en clair (F125).
    pub error: Option<String>,
}

/// Sélecteur de source (F117, F121).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerView {
    /// Ce que montre le sélecteur.
    pub stage: PickerStageView,
    /// « Définition : 1080p » ou « Définition : Source (1440p) ».
    pub definition: String,
    /// « Rythme : 30 images/s » ou « Rythme : Fluide (60 images/s) ».
    pub smoothness: String,
    /// Les deux réglages peuvent encore changer.
    pub can_change_quality: bool,
}

/// Contenu du sélecteur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerStageView {
    /// Liste en préparation.
    Loading,
    /// Sources à choisir (sélecteur du client).
    List(Vec<SourceItemView>),
    /// Sélecteur du système à ouvrir (macOS), une fois la qualité choisie.
    System,
    /// Source choisie, ou sélecteur du système ouvert : le texte le dit.
    Waiting(String),
}

/// Source proposée dans le sélecteur du client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceItemView {
    /// Place dans la liste, à rendre par `ShareIntent::Pick`.
    pub index: usize,
    /// Titre de la fenêtre ou nom de l'écran.
    pub title: String,
    /// « Écran », « Fenêtre · notepad.exe », « … · réduite ».
    pub detail: String,
}

/// Partage en cours dans un canal vocal (F120).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareItemView {
    /// Partageur.
    pub sharer: UserId,
    /// « alice partage son écran », « … une fenêtre ».
    pub label: String,
    /// Sans son (F122).
    pub silent: bool,
    /// Regardé en ce moment.
    pub watching: bool,
    /// « Regarder » proposé : dans ce vocal, partage d'un autre.
    pub can_watch: bool,
    /// « Arrêter » proposé à un admin, pour le partage d'un autre (F124).
    pub can_stop: bool,
}

/// Partage regardé (F120, F123).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerView {
    /// Serveur du partage.
    pub server: ServerId,
    /// Partageur.
    pub sharer: UserId,
    /// « Écran de alice ».
    pub title: String,
    /// « Sans son » (F122).
    pub silent: Option<String>,
    /// Image demandée, pas encore acceptée par le serveur.
    pub waiting: bool,
    /// Volume du partage, à part des voix (F123).
    pub volume: SliderView,
    /// Affiché en plein écran, dans sa propre fenêtre.
    pub fullscreen: bool,
}
