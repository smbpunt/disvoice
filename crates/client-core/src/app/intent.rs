//! Actions de l'utilisateur, telles que l'interface les transmet au modèle.

use std::path::PathBuf;

use disvoice_protocol::{
    ADMIN_TOKEN_BYTES, CategoryId, ChannelAudience, ChannelId, HistoryMode, MAX_MESSAGE_CHARS,
    MAX_NAME_CHARS, MAX_PASSWORD_CHARS, MessageId, Role, UserId,
};

use super::view::ChannelKindView;
use crate::audio::{Activation, DeviceChoice, MouseButton, NoiseReduction};
use crate::servers::ServerId;

/// Champ de saisie de l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Ajout d'un serveur : hôte.
    Host,
    /// Ajout d'un serveur : port.
    Port,
    /// Ajout d'un serveur : pseudo.
    Nickname,
    /// Ajout d'un serveur : mot de passe du serveur, facultatif.
    Password,
    /// Mot de passe redemandé pour un serveur déjà ajouté.
    PromptPassword,
    /// Message en cours d'écriture ou de modification.
    Composer,
    /// Chemin du fichier d'identité à exporter ou importer (F03).
    IdentityPath,
    /// Jeton admin du premier démarrage (F42).
    AdminToken,
    /// Administration : nom d'une nouvelle catégorie.
    NewCategory,
    /// Administration : nom d'un nouveau canal.
    NewChannel,
    /// Administration : nouveau nom d'une catégorie ou d'un canal.
    Rename,
    /// Administration : nom du serveur.
    ServerName,
    /// Administration : nouveau mot de passe du serveur.
    ServerPassword,
    /// Administration : durée de bannissement saisie (ex. « 2h », « 3j »).
    BanDuration,
}

impl Field {
    /// Tous les champs.
    pub const ALL: [Field; 14] = [
        Field::Host,
        Field::Port,
        Field::Nickname,
        Field::Password,
        Field::PromptPassword,
        Field::Composer,
        Field::IdentityPath,
        Field::AdminToken,
        Field::NewCategory,
        Field::NewChannel,
        Field::Rename,
        Field::ServerName,
        Field::ServerPassword,
        Field::BanDuration,
    ];

    /// Nombre maximal de caractères saisissables.
    pub fn max_chars(self) -> Option<usize> {
        match self {
            Field::Port => Some(5),
            Field::Password | Field::PromptPassword | Field::ServerPassword => {
                Some(MAX_PASSWORD_CHARS)
            }
            Field::Composer => Some(MAX_MESSAGE_CHARS),
            Field::AdminToken => Some(ADMIN_TOKEN_BYTES * 2),
            Field::NewCategory | Field::NewChannel | Field::Rename | Field::ServerName => {
                Some(MAX_NAME_CHARS)
            }
            Field::BanDuration => Some(16),
            Field::Host | Field::Nickname | Field::IdentityPath => None,
        }
    }

    /// Le texte est-il masqué à l'écran (mot de passe) ?
    pub fn masked(self) -> bool {
        match self {
            Field::Password | Field::PromptPassword | Field::ServerPassword => true,
            Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::BanDuration => false,
        }
    }
}

/// Réglage à curseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slider {
    /// Seuil d'activation vocale (F20).
    Threshold,
    /// Gain du micro (F23).
    Gain,
    /// Volume local d'un utilisateur du serveur affiché (F24).
    UserVolume(UserId),
    /// Volume des sons d'interface (F60).
    CueVolume,
}

/// Sens d'un pas (curseur, déplacement, débit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Vers le bas (valeur plus faible, ou position plus haute dans la liste).
    Down,
    /// Vers le haut (valeur plus forte, ou position plus basse dans la liste).
    Up,
}

/// Onglet du menu d'administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTab {
    /// Catégories et canaux (F13, F26).
    Channels,
    /// Membres : expulser, bannir, promouvoir (F41).
    Members,
    /// Nom et mot de passe du serveur.
    Server,
}

/// Onglet de la page de réglages (F61).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    /// Audio et micro (F62).
    Audio,
    /// Export et import de l'identité (F63).
    Identity,
    /// Journaux du client (F64).
    Logs,
}

impl SettingsTab {
    /// Tous les onglets, dans l'ordre d'affichage.
    pub const ALL: [SettingsTab; 3] =
        [SettingsTab::Audio, SettingsTab::Identity, SettingsTab::Logs];

    /// Libellé de l'onglet.
    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Audio => "Audio et micro",
            SettingsTab::Identity => "Identité",
            SettingsTab::Logs => "Journaux",
        }
    }
}

/// Filtre de niveau des journaux (F64) : niveau minimal affiché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LogLevelFilter {
    /// Toutes les lignes, détails de mise au point compris.
    #[default]
    All,
    /// Informations, avertissements et erreurs.
    Info,
    /// Avertissements et erreurs.
    Warn,
    /// Erreurs seules.
    Error,
}

impl LogLevelFilter {
    /// Tous les filtres, dans l'ordre d'affichage.
    pub const ALL: [LogLevelFilter; 4] = [
        LogLevelFilter::All,
        LogLevelFilter::Info,
        LogLevelFilter::Warn,
        LogLevelFilter::Error,
    ];

    /// Libellé du filtre.
    pub fn label(self) -> &'static str {
        match self {
            LogLevelFilter::All => "Tout",
            LogLevelFilter::Info => "Infos",
            LogLevelFilter::Warn => "Avertissements",
            LogLevelFilter::Error => "Erreurs",
        }
    }
}

/// Modificateurs (Ctrl, Maj, Alt, Cmd) tenus lors d'un appui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modifiers {
    /// Aucun.
    None,
    /// Au moins un : c'est une combinaison.
    Held,
}

/// Modificateur du clavier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModifierKey {
    /// Ctrl.
    Control,
    /// Alt (Option).
    Alt,
    /// Maj.
    Shift,
    /// Cmd (Windows).
    Command,
}

impl ModifierKey {
    /// Nom de touche retenu quand le modificateur sert seul de touche de
    /// push-to-talk.
    pub(crate) fn key_name(self) -> &'static str {
        match self {
            Self::Control => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Command => "cmd",
        }
    }
}

/// Touche du clavier appuyée pendant la saisie de la touche de
/// push-to-talk, telle que l'interface la reçoit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyPress {
    /// Nom de la touche donné par l'interface (« f13 », « a »…).
    pub key: String,
    /// Modificateurs tenus.
    pub modifiers: Modifiers,
}

/// Catégorie ou canal visé par une action d'administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTarget {
    /// Catégorie.
    Category(CategoryId),
    /// Canal.
    Channel(ChannelId),
}

/// Durée de bannissement proposée (F41).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BanChoice {
    /// Une heure.
    Hour,
    /// Un jour.
    Day,
    /// Une semaine.
    Week,
    /// Trente jours.
    Month,
    /// Durée saisie dans [`Field::BanDuration`].
    Custom,
    /// Définitif.
    Permanent,
}

impl BanChoice {
    /// Tous les choix, dans l'ordre d'affichage.
    pub const ALL: [BanChoice; 6] = [
        BanChoice::Hour,
        BanChoice::Day,
        BanChoice::Week,
        BanChoice::Month,
        BanChoice::Custom,
        BanChoice::Permanent,
    ];
}

/// Action du menu d'administration (F13, F26, F40, F41), réservé aux
/// admins ; le serveur reste seul juge des droits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminIntent {
    /// Ouvre le menu pour le serveur affiché.
    Open,
    /// Change d'onglet.
    ShowTab(AdminTab),
    /// Crée une catégorie nommée par [`Field::NewCategory`].
    CreateCategory,
    /// Type du prochain canal créé.
    SetNewChannelKind(ChannelKindView),
    /// Catégorie du prochain canal créé (`None` : hors catégorie).
    SetNewChannelCategory(Option<CategoryId>),
    /// Crée un canal nommé par [`Field::NewChannel`].
    CreateChannel,
    /// Commence à renommer une catégorie ou un canal.
    StartRename(AdminTarget),
    /// Valide le nouveau nom saisi dans [`Field::Rename`].
    ConfirmRename,
    /// Monte ou descend une catégorie ou un canal parmi ses voisins.
    Move(AdminTarget, Step),
    /// Range un canal dans la catégorie suivante (puis hors catégorie).
    MoveToNextCategory(ChannelId),
    /// Supprime une catégorie ou un canal, après confirmation.
    Delete(AdminTarget),
    /// Débit d'un canal vocal, par pas de 16 kbit/s (F26).
    StepBitrate(ChannelId, Step),
    /// Historique d'un canal : complet ou depuis l'arrivée (F57).
    SetChannelHistory(ChannelId, HistoryMode),
    /// Canal pour tous ou réservé aux admins (F73).
    SetChannelAudience(ChannelId, ChannelAudience),
    /// Expulse un utilisateur, après confirmation.
    Kick(UserId),
    /// Ouvre le choix de la durée de bannissement d'un utilisateur.
    StartBan(UserId),
    /// Choisit la durée du bannissement en cours.
    SelectBan(BanChoice),
    /// Valide le bannissement en cours.
    ConfirmBan,
    /// Promeut ou rétrograde un utilisateur.
    SetRole(UserId, Role),
    /// Renomme le serveur avec [`Field::ServerName`].
    RenameServer,
    /// Protège le serveur par le mot de passe de [`Field::ServerPassword`].
    SetPassword,
    /// Rend le serveur public (sans mot de passe).
    MakePublic,
    /// Confirme l'action en attente (suppression, expulsion).
    Confirm,
}

/// Action de l'utilisateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Le texte d'un champ a changé.
    Edit(Field, String),
    /// Entrée dans un champ : valide le formulaire ou envoie le message.
    Submit(Field),
    /// Échap : ferme la fenêtre ou le panneau ouvert, ou annule la
    /// modification d'un message. L'alerte d'empreinte exige un choix
    /// explicite.
    Cancel,
    /// Clic hors de la popup ouverte : la ferme si rien n'y a été modifié
    /// (F68), jamais pour l'alerte d'empreinte (F69).
    DismissOutside,
    /// Tab dans un champ : passe au champ suivant du formulaire, en
    /// revenant au premier après le dernier (F71).
    FocusNext(Field),
    /// Maj+Tab dans un champ : revient au champ précédent (F71).
    FocusPrevious(Field),
    /// Ouvre le formulaire d'ajout d'un serveur (F01).
    OpenAddServer,
    /// Valide le formulaire d'ajout d'un serveur.
    ConfirmAddServer,
    /// Lien d'invitation cliqué, transmis tel quel par le système (F105) :
    /// le modèle l'analyse, et rien n'est ajouté ni contacté sans
    /// validation.
    OpenInvite(String),
    /// Le lien d'invitation du serveur affiché vient d'être copié (F104).
    InviteCopied,
    /// Valide le mot de passe redemandé.
    ConfirmPassword,
    /// Affiche un serveur de la barre latérale (F05, F06).
    SelectServer(ServerId),
    /// Relance la connexion arrêtée d'un serveur.
    Reconnect(ServerId),
    /// Demande à retirer un serveur de la liste ; une confirmation suit
    /// (F70).
    RemoveServer(ServerId),
    /// Confirme le retrait demandé.
    ConfirmRemoveServer,
    /// Ouvre le chat d'un canal, texte ou vocal (F06, F11).
    SelectChannel(ChannelId),
    /// Charge la page d'historique précédente (F32).
    LoadOlder,
    /// Envoie le message en cours, ou la modification en cours (F30, F33).
    SendDraft,
    /// Modifie un de ses messages (F33).
    StartEdit(MessageId),
    /// Supprime un message : le sien, ou n'importe lequel pour un admin
    /// (F33, F34).
    DeleteMessage(MessageId),
    /// Alerte d'empreinte : faire confiance au nouveau certificat.
    TrustCertificate,
    /// Alerte d'empreinte : refuser le nouveau certificat.
    RejectCertificate,
    /// Ferme le bandeau d'information.
    DismissNotice,
    /// Rejoint un canal vocal du serveur affiché et affiche son chat ; le
    /// canal vocal actif d'un autre serveur est quitté (F07).
    JoinVoice(ChannelId),
    /// Quitte le canal vocal actif (raccrocher).
    LeaveVoice,
    /// Coupe ou rouvre le micro (F21).
    ToggleMic,
    /// Coupe ou rouvre le casque ; le casque coupé coupe aussi le micro (F21).
    ToggleDeafen,
    /// Fiche d'un utilisateur du serveur affiché : volume local (F24).
    OpenUser(UserId),
    /// Place un curseur, en millièmes de sa course (0 à 1000).
    Slide(Slider, u16),
    /// Avance un curseur d'un pas.
    Nudge(Slider, Step),
    /// Ouvre la page de réglages, sur l'onglet audio (F61).
    OpenSettings,
    /// Affiche un onglet de la page de réglages (F61).
    ShowSettingsTab(SettingsTab),
    /// Filtre les journaux par niveau (F64).
    FilterLogs(LogLevelFilter),
    /// Ouvre ou ferme le menu sur le nom du serveur affiché (F65).
    ToggleServerMenu,
    /// Choisit le micro (F22).
    SelectInput(DeviceChoice),
    /// Choisit la sortie audio (F22).
    SelectOutput(DeviceChoice),
    /// Niveau de réduction de bruit (F126).
    SetNoiseReduction(NoiseReduction),
    /// Mode d'activation du micro (F99).
    SetActivation(Activation),
    /// Attend la prochaine touche ou le prochain bouton de souris pour en
    /// faire la touche de push-to-talk (F100).
    StartKeyCapture,
    /// Touche du clavier appuyée pendant la saisie (F100).
    CaptureKey(KeyPress),
    /// Bouton de souris appuyé pendant la saisie (F100).
    CaptureMouse(MouseButton),
    /// Modificateurs tenus, à chaque appui ou relâchement de l'un d'eux,
    /// pendant la saisie (F100).
    ModifiersChanged(Vec<ModifierKey>),
    /// Commence le test du micro (F127).
    StartMicTest,
    /// Arrête l'enregistrement du test, qui est alors rejoué, ou la
    /// relecture (F127).
    StopMicTest,
    /// Active ou coupe l'annulation d'écho (F23).
    ToggleEchoCancellation,
    /// Coche ou décoche « Sons d'interface » (F60).
    ToggleCues,
    /// Chemin choisi dans un sélecteur de fichier natif.
    PathChosen(PathBuf),
    /// Exporte l'identité vers le chemin saisi.
    ExportIdentity,
    /// Importe l'identité du chemin saisi ; demande d'abord confirmation.
    ImportIdentity,
    /// Confirme l'import qui remplace l'identité actuelle.
    ConfirmImport,
    /// Ouvre la saisie du jeton admin du premier démarrage (F42).
    OpenAdminToken,
    /// Envoie le jeton admin saisi.
    RedeemToken,
    /// Menu d'administration.
    Admin(AdminIntent),
}
