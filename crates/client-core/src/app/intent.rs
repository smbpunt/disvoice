//! Actions de l'utilisateur, telles que l'interface les transmet au modèle.

use std::path::PathBuf;

mod admin;
mod library;
mod settings;
mod share;

use disvoice_protocol::{
    ADMIN_TOKEN_BYTES, ChannelId, MAX_MESSAGE_CHARS, MAX_NAME_CHARS, MAX_PASSWORD_CHARS, MessageId,
    UserId,
};

use super::interface_prefs::{Appearance, ThemeChoice};
use super::library::MAX_FOLDER_NAME_CHARS;
use super::viewer_window::WindowPlacement;
use crate::audio::{Activation, DeviceChoice, MouseButton, NoiseReduction};
use crate::i18n::LanguageChoice;
pub use crate::input::{ModifierKey, Modifiers, ShortcutAction, ShortcutLine};
use crate::servers::ServerId;
pub use admin::{AdminIntent, AdminTab, AdminTarget, BanChoice, Moderation};
pub use library::{DropTarget, LibraryIntent};
pub use settings::{LogLevelFilter, SettingsTab};
pub use share::ShareIntent;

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
    /// « Vos serveurs » : nom du dossier en cours de renommage (F176).
    FolderName,
}

impl Field {
    /// Tous les champs.
    pub const ALL: [Field; 15] = [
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
        Field::FolderName,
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
            Field::FolderName => Some(MAX_FOLDER_NAME_CHARS),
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
            | Field::BanDuration
            | Field::FolderName => false,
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
    /// Volume des voix de la barre d'appel, appliqué par-dessus le volume
    /// de chaque utilisateur (F182).
    VoiceVolume,
    /// Volume du partage regardé (F123).
    ShareVolume,
}

/// Point d'une barre de curseur où l'on clique ou glisse : décalage
/// depuis son bord gauche et longueur de la barre, en points entiers. Le
/// décalage peut sortir de la barre (glisser au-delà d'un bord) ; la
/// longueur n'est jamais nulle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackPoint {
    offset: i32,
    length: u32,
}

impl TrackPoint {
    /// Point à `offset` du bord gauche d'une barre longue de `length` ;
    /// `None` pour une barre de longueur nulle.
    pub fn new(offset: i32, length: u32) -> Option<Self> {
        (length > 0).then_some(Self { offset, length })
    }

    /// Place sur la barre, de 0 (bord gauche) à 1 (bord droit), bornée.
    pub(crate) fn fraction(self) -> f32 {
        // Des points d'une fenêtre : loin des limites de précision d'un f64.
        let fraction = f64::from(self.offset) / f64::from(self.length);
        fraction.clamp(0.0, 1.0) as f32
    }
}

/// Sens d'un pas (déplacement, débit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Vers le bas (valeur plus faible, ou position plus haute dans la liste).
    Down,
    /// Vers le haut (valeur plus forte, ou position plus basse dans la liste).
    Up,
}

/// Touche du clavier appuyée pendant la saisie de la touche de
/// push-to-talk ou d'un raccourci, telle que l'interface la reçoit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyPress {
    /// Nom de la touche donné par l'interface (« f13 », « a »…).
    pub key: String,
    /// Modificateurs tenus.
    pub modifiers: Modifiers,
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
    /// Flèche haut dans un champ : pseudo précédent de la liste proposée
    /// par la zone d'écriture (F113) ; sans liste, rien.
    ArrowUp(Field),
    /// Flèche bas dans un champ : pseudo suivant de la liste proposée
    /// (F113) ; sans liste, rien.
    ArrowDown(Field),
    /// Clic sur un pseudo de la liste proposée, par sa place (F113).
    PickSuggestion(usize),
    /// Le curseur d'un champ est à cette place, en octets ; la zone
    /// d'écriture s'en sert pour trouver la mention en cours (F113).
    Caret(Field, usize),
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
    /// Affiche un serveur, seul à l'écran (F06, F165).
    SelectServer(ServerId),
    /// Affiche l'accueil : onglet « Accueil » de la barre du haut, ou
    /// « ← Accueil » dans un serveur (F164, F165).
    OpenHome,
    /// Affiche l'onglet « Vos serveurs » de la barre du haut (F164).
    OpenServers,
    /// Clic sur le salon nommé par la barre d'appel : ramène à la vue
    /// d'appel (F166).
    OpenCall,
    /// Clic sur une carte de l'accueil : affiche ce serveur sur son canal
    /// le plus actif (F153).
    OpenHomeCard(ServerId),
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
    /// Révèle un spoiler d'un message du canal affiché, par son rang dans
    /// le message, chez moi seulement (F193).
    RevealSpoiler(MessageId, usize),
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
    /// Clic ou glisser sur la barre d'un curseur : la valeur sous ce point,
    /// bornée et arrondie au pas du curseur (R6). Au-delà d'un bord, la
    /// borne de ce côté. La valeur s'applique tout de suite, elle n'est
    /// enregistrée qu'au relâchement.
    Slide(Slider, TrackPoint),
    /// Bouton relâché après un clic ou un glisser sur la barre d'un
    /// curseur, sur la barre ou ailleurs : la valeur atteinte est
    /// enregistrée, une seule fois, si elle a changé depuis l'appui (R6).
    ReleaseSlider(Slider),
    /// La fenêtre du partage regardé a bougé ou changé de taille : sa
    /// place est gardée (F154).
    PlaceViewerWindow(WindowPlacement),
    /// Ouvre la page de réglages, sur l'onglet audio (F61).
    OpenSettings,
    /// Affiche un onglet de la page de réglages (F61).
    ShowSettingsTab(SettingsTab),
    /// Filtre les journaux par niveau (F64).
    FilterLogs(LogLevelFilter),
    /// Ouvre ou referme les réglages audio avancés (F146).
    ToggleAdvancedAudio,
    /// Clic sur le numéro de version, avec le nombre de clics rapprochés
    /// compté par le système : le troisième ouvre les journaux (F149).
    ClickVersion(usize),
    /// Dossier choisi pour l'export des journaux (F148).
    ExportLogs(PathBuf),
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
    /// faire la touche de push-to-talk (F100), comme « Modifier » sur sa
    /// ligne de l'onglet « Raccourcis ».
    StartKeyCapture,
    /// Touche du clavier appuyée pendant la saisie (F100).
    CaptureKey(KeyPress),
    /// Bouton de souris appuyé pendant la saisie, avec les modificateurs
    /// tenus lors du clic (F100, F143).
    CaptureMouse(MouseButton, Modifiers),
    /// Modificateurs tenus, à chaque appui ou relâchement de l'un d'eux,
    /// pendant la saisie (F100, F143).
    ModifiersChanged(Vec<ModifierKey>),
    /// « Modifier » sur une ligne des raccourcis : attend la prochaine
    /// touche ou le prochain bouton de souris, avec ses modificateurs pour
    /// le micro et le casque (F142, F143).
    EditShortcut(ShortcutLine),
    /// « Effacer » sur une ligne des raccourcis (F142).
    ClearShortcut(ShortcutLine),
    /// Commence le test du micro (F127).
    StartMicTest,
    /// Arrête l'enregistrement du test, qui est alors rejoué, ou la
    /// relecture (F127).
    StopMicTest,
    /// Active ou coupe l'annulation d'écho (F23).
    ToggleEchoCancellation,
    /// Coche ou décoche « Sons d'interface » (F60).
    ToggleCues,
    /// Thème choisi dans l'onglet « Apparence » (F161).
    SetTheme(ThemeChoice),
    /// Langue choisie dans l'onglet « Apparence » (F186).
    SetLanguage(LanguageChoice),
    /// Apparence du système, donnée par l'interface au lancement et à
    /// chacun de ses changements (F162).
    SystemAppearance(Appearance),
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
    /// Modération vocale depuis la fiche d'un participant, pour un admin
    /// (F108, F110, F111) ; le serveur reste seul juge des droits.
    Moderate(Moderation),
    /// Partage d'écran (F117–F124).
    Share(ShareIntent),
    /// Clic sur une entrée de « On parle de vous » : affiche ce salon de ce
    /// serveur (F170).
    OpenHomeChannel(ServerId, ChannelId),
    /// « Rejoindre » d'une carte de l'accueil, « Rejoindre l'appel » ou
    /// « Revenir à l'appel » de l'accueil calme : affiche le serveur et
    /// rejoint ce salon vocal (F169, F171).
    JoinFromHome(ServerId, ChannelId),
    /// « Voir les {n} autres mentions » : déplie « On parle de vous »
    /// (F170).
    ShowAllMentions,
    /// Rangement de l'onglet « Vos serveurs » (F173 à F179).
    Library(LibraryIntent),
}
