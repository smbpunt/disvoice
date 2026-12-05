//! Panneaux affichés, déjà calculés : page de réglages (audio, identité,
//! journaux), administration, jeton admin, fiche d'un utilisateur.

use disvoice_protocol::{CategoryId, ChannelId, Role, UserId};

use super::super::intent::{
    AdminIntent, AdminTab, BanChoice, Intent, LogLevelFilter, SettingsTab, Slider,
};
use super::super::log_view::LogLine;
use super::{AppView, ChannelKindView, FieldView, ModalView, ShortcutsView};
use crate::audio::{Activation, DeviceChoice, NoiseReduction};

/// Curseur : cases allumées, valeur affichée et place sur la course.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliderView {
    /// Réglage.
    pub slider: Slider,
    /// Libellé.
    pub label: String,
    /// Valeur lisible.
    pub value: String,
    /// Position sur la course, de 0 à 1000 (repère du seuil sur le niveau
    /// du micro).
    pub permille: u16,
    /// Nombre de cases, chacune cliquable par `Intent::Slide`.
    pub cells: u16,
    /// Cases allumées, en partant de la première (F155).
    pub lit: u16,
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

/// Touche de push-to-talk (F100, F103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushToTalkView {
    /// Libellé de la touche choisie, ou « Aucune ».
    pub key: String,
    /// Libellé du bouton de saisie.
    pub button: String,
    /// En attente d'une touche : l'interface transmet la prochaine touche
    /// ou le prochain bouton de souris.
    pub capturing: bool,
    /// Consigne ou problème à afficher (touche à choisir, combinaison
    /// refusée, push-to-talk indisponible).
    pub hint: Option<String>,
    /// Le système refuse la lecture des touches : l'interface propose
    /// d'ouvrir ses réglages (F103).
    pub system_settings: bool,
}

/// Zone « Tester mon micro » (F127).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicTestView {
    /// Libellé du bouton.
    pub label: String,
    /// Action du bouton.
    pub intent: Intent,
    /// Explication de l'étape en cours.
    pub hint: String,
}

/// Réglages audio (F20, F22, F23, F99, F100, F126, F127) et sons
/// d'interface (F60).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioView {
    /// Périphériques.
    pub devices: DevicesView,
    /// Mode d'activation du micro.
    pub activation: Activation,
    /// Touche de push-to-talk.
    pub push_to_talk: PushToTalkView,
    /// Raccourcis (F142 à F145), en attendant leur onglet.
    pub shortcuts: ShortcutsView,
    /// Seuil d'activation vocale.
    pub threshold: SliderView,
    /// Gain du micro.
    pub gain: SliderView,
    /// Niveau du micro, quand la chaîne audio tourne.
    pub level: Option<LevelView>,
    /// Niveau de réduction de bruit.
    pub noise_reduction: NoiseReduction,
    /// Le niveau choisi n'est pas celui appliqué (« Avancée » indisponible
    /// sur cette machine) : phrase à afficher sous le choix.
    pub noise_notice: Option<String>,
    /// Test du micro.
    pub mic_test: MicTestView,
    /// Annulation d'écho activée.
    pub echo_cancellation: bool,
    /// Case « Sons d'interface » cochée.
    pub cues: bool,
    /// Volume des sons d'interface.
    pub cue_volume: SliderView,
}

impl AppView {
    /// L'interface doit-elle transmettre la prochaine touche ou le prochain
    /// bouton de souris (saisie de la touche de push-to-talk, F100, ou d'un
    /// raccourci, F143) ?
    pub fn captures_input(&self) -> bool {
        match &self.modal {
            Some(ModalView::Settings(settings)) => match settings.as_ref() {
                SettingsView::Audio(audio) => {
                    audio.push_to_talk.capturing || audio.shortcuts.capturing()
                }
                SettingsView::Identity(_) | SettingsView::Logs(_) => false,
            },
            Some(
                ModalView::AddServer(_)
                | ModalView::Fingerprint(_)
                | ModalView::InviteMismatch(_)
                | ModalView::Password(_)
                | ModalView::RemoveServer(_)
                | ModalView::Admin(_)
                | ModalView::AdminToken(_)
                | ModalView::User(_),
            )
            | None => false,
        }
    }
}

/// Page de réglages (F61) : l'onglet affiché et son contenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsView {
    /// Audio et micro (F62).
    Audio(Box<AudioView>),
    /// Export et import de l'identité (F63).
    Identity(IdentityView),
    /// Journaux du client (F64).
    Logs(LogsView),
}

impl SettingsView {
    /// Onglet affiché.
    pub fn tab(&self) -> SettingsTab {
        match self {
            SettingsView::Audio(_) => SettingsTab::Audio,
            SettingsView::Identity(_) => SettingsTab::Identity,
            SettingsView::Logs(_) => SettingsTab::Logs,
        }
    }
}

/// Onglet « Journaux » (F64).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogsView {
    /// Filtre de niveau choisi.
    pub filter: LogLevelFilter,
    /// Lignes qui passent le filtre, la plus récente en tête.
    pub lines: Vec<LogLine>,
    /// Lecture du fichier impossible.
    pub error: Option<String>,
}

impl LogsView {
    /// Texte copié par « Copier » : les lignes affichées, dans l'ordre du
    /// fichier.
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self
            .lines
            .iter()
            .rev()
            .map(|line| line.text.as_str())
            .collect();
        lines.join("\n")
    }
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
    /// Historique : complet ou depuis l'arrivée (F57).
    pub history: ChannelSettingView,
    /// Accès : tous ou réservé aux admins (F73).
    pub audience: ChannelSettingView,
    /// Droit de partager l'écran d'un canal vocal (F119).
    pub share: Option<ChannelSettingView>,
    /// En cours de renommage.
    pub renaming: bool,
    /// Peut monter dans sa catégorie.
    pub can_up: bool,
    /// Peut descendre dans sa catégorie.
    pub can_down: bool,
}

/// Réglage d'un canal, changé d'un clic vers l'autre valeur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSettingView {
    /// Valeur actuelle en toutes lettres.
    pub label: String,
    /// La valeur diffère de celle par défaut (historique complet, canal
    /// réservé, partage restreint) : à mettre en évidence.
    pub highlighted: bool,
    /// Action d'un clic : passer à l'autre valeur (à la suivante pour le
    /// droit de partager).
    pub action: AdminIntent,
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

/// Fiche d'un utilisateur (F24), avec le menu de modération vocale pour
/// un admin (F108, F110, F111).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserCardView {
    /// Pseudo.
    pub nickname: String,
    /// Volume local ; absent pour soi-même.
    pub volume: Option<SliderView>,
    /// Micro coupé par un admin (F109).
    pub server_muted: bool,
    /// Modération vocale ; absente pour un membre et sur soi-même.
    pub moderation: Option<super::ModerationView>,
}
