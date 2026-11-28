//! Panneaux affichés, déjà calculés : réglages audio, administration,
//! identité, jeton admin, fiche d'un utilisateur.

use disvoice_protocol::{CategoryId, ChannelId, Role, UserId};

use super::super::intent::{AdminTab, BanChoice, Slider};
use super::{ChannelKindView, FieldView};
use crate::audio::DeviceChoice;

/// Curseur : course en millièmes et valeur affichée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliderView {
    /// Réglage.
    pub slider: Slider,
    /// Libellé.
    pub label: String,
    /// Valeur lisible.
    pub value: String,
    /// Position sur la course, de 0 à 1000.
    pub permille: u16,
}

/// Périphérique proposé (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceOption {
    /// Choix à transmettre.
    pub choice: DeviceChoice,
    /// Nom lisible.
    pub name: String,
    /// Choix actuel.
    pub selected: bool,
}

/// Périphériques disponibles (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicesView {
    /// Énumération en cours.
    Loading,
    /// Entrées et sorties, « par défaut du système » en tête.
    Ready {
        /// Micros.
        inputs: Vec<DeviceOption>,
        /// Sorties.
        outputs: Vec<DeviceOption>,
    },
    /// Énumération impossible.
    Failed(String),
}

/// Niveau du micro en direct (F20), sur la même échelle que le seuil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelView {
    /// Position sur la course, de 0 à 1000.
    pub permille: u16,
    /// Au-dessus du seuil : la voix serait transmise.
    pub above_threshold: bool,
}

/// Réglages audio (F20, F22, F23) et sons d'interface (F60).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsView {
    /// Périphériques.
    pub devices: DevicesView,
    /// Seuil d'activation vocale.
    pub threshold: SliderView,
    /// Gain du micro.
    pub gain: SliderView,
    /// Niveau du micro, quand la chaîne audio tourne.
    pub level: Option<LevelView>,
    /// Réduction de bruit activée.
    pub noise_suppression: bool,
    /// Annulation d'écho activée.
    pub echo_cancellation: bool,
    /// Case « Sons d'interface » cochée.
    pub cues: bool,
    /// Volume des sons d'interface.
    pub cue_volume: SliderView,
}

/// Catégorie possible d'un nouveau canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentOption {
    /// Catégorie ; `None` : hors catégorie.
    pub id: Option<CategoryId>,
    /// Nom.
    pub name: String,
    /// Choix actuel.
    pub selected: bool,
}

/// Catégorie dans le menu d'administration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategoryView {
    /// Catégorie.
    pub id: CategoryId,
    /// Nom.
    pub name: String,
    /// En cours de renommage : le champ s'affiche à sa place.
    pub renaming: bool,
    /// Peut monter.
    pub can_up: bool,
    /// Peut descendre.
    pub can_down: bool,
}

/// Canal dans le menu d'administration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminChannelView {
    /// Canal.
    pub id: ChannelId,
    /// Nom.
    pub name: String,
    /// Texte ou vocal.
    pub kind: ChannelKindView,
    /// Nom de sa catégorie, ou « Hors catégorie ».
    pub category: String,
    /// Débit d'un canal vocal (F26).
    pub bitrate: Option<String>,
    /// Le débit peut baisser.
    pub can_slower: bool,
    /// Le débit peut monter.
    pub can_faster: bool,
    /// En cours de renommage.
    pub renaming: bool,
    /// Peut monter dans sa catégorie.
    pub can_up: bool,
    /// Peut descendre dans sa catégorie.
    pub can_down: bool,
}

/// Utilisateur en ligne dans le menu d'administration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMemberView {
    /// Utilisateur.
    pub id: UserId,
    /// Pseudo.
    pub nickname: String,
    /// Rôle en toutes lettres, « (vous) » pour soi-même.
    pub role: String,
    /// Promotion ou rétrogradation proposée.
    pub role_change: RoleChange,
    /// L'utilisateur lui-même : ni expulsion ni bannissement.
    pub me: bool,
}

/// Changement de rôle proposé pour un membre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChange {
    /// Libellé du bouton.
    pub label: String,
    /// Rôle donné.
    pub role: Role,
}

/// Durée de bannissement proposée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanOption {
    /// Choix.
    pub choice: BanChoice,
    /// Libellé.
    pub label: String,
    /// Choix actuel.
    pub selected: bool,
}

/// Bannissement en préparation (F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanView {
    /// Pseudo visé.
    pub nickname: String,
    /// Durées proposées.
    pub choices: Vec<BanOption>,
    /// Durée saisie, affichée pour le choix « autre durée ».
    pub custom: Option<FieldView>,
    /// Durée invalide.
    pub error: Option<String>,
}

/// Menu d'administration (F13, F26, F40, F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminView {
    /// Nom du serveur administré.
    pub title: String,
    /// Onglet affiché.
    pub tab: AdminTab,
    /// Refus du serveur ou erreur de saisie.
    pub error: Option<String>,
    /// Confirmation demandée avant une action destructrice.
    pub confirm: Option<String>,
    /// Nom d'une nouvelle catégorie.
    pub new_category: FieldView,
    /// Nom d'un nouveau canal.
    pub new_channel: FieldView,
    /// Type du nouveau canal.
    pub new_kind: ChannelKindView,
    /// Catégories possibles du nouveau canal.
    pub parents: Vec<ParentOption>,
    /// Catégories, dans l'ordre.
    pub categories: Vec<AdminCategoryView>,
    /// Canaux, dans l'ordre.
    pub channels: Vec<AdminChannelView>,
    /// Nouveau nom en cours de saisie.
    pub rename: Option<FieldView>,
    /// Utilisateurs en ligne.
    pub members: Vec<AdminMemberView>,
    /// Bannissement en préparation.
    pub ban: Option<BanView>,
    /// Nom du serveur.
    pub server_name: FieldView,
    /// Nouveau mot de passe.
    pub server_password: FieldView,
    /// Accès actuel en toutes lettres.
    pub access: String,
}

/// Export et import de l'identité (F03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityView {
    /// Clé publique actuelle.
    pub public_key: String,
    /// Chemin du fichier.
    pub path: FieldView,
    /// Avertissement avant de remplacer l'identité.
    pub confirm: Option<String>,
    /// Opération réussie.
    pub message: Option<String>,
    /// Échec.
    pub error: Option<String>,
    /// Opération en cours.
    pub busy: bool,
}

/// Jeton admin du premier démarrage (F42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenView {
    /// Jeton saisi.
    pub token: FieldView,
    /// Refus.
    pub error: Option<String>,
    /// Réponse attendue.
    pub busy: bool,
}

/// Fiche d'un utilisateur (F24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserCardView {
    /// Pseudo.
    pub nickname: String,
    /// Volume local ; absent pour soi-même.
    pub volume: Option<SliderView>,
}
