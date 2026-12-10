//! Actions de l'utilisateur, telles que l'interface les transmet au modèle.

use std::ops::Range;
use std::path::PathBuf;

mod admin;
mod field;
mod library;
mod message_menu;
mod pins;
mod react;
mod reply;
mod search;
mod settings;
mod share;

use disvoice_protocol::{ChannelId, MessageId, UserId};

use super::composer::FormatButton;
use super::interface_prefs::{Appearance, ThemeChoice};
use super::thread::ScrollReport;
use super::viewer_window::WindowPlacement;
use crate::audio::{Activation, DeviceChoice, MouseButton, NoiseReduction};
use crate::i18n::LanguageChoice;
pub use crate::input::{ModifierKey, Modifiers, ShortcutAction, ShortcutLine};
use crate::servers::ServerId;
pub use admin::{AdminIntent, AdminTab, AdminTarget, BanChoice, Moderation};
pub use field::Field;
pub use library::{DropTarget, LibraryIntent};
pub use message_menu::MessageMenuIntent;
pub use pins::PinIntent;
pub use react::{HoverSpot, PointerMove, ReactIntent};
pub use reply::ReplyIntent;
pub use search::{SearchIntent, SearchScopeChoice};
pub use settings::{LogLevelFilter, SettingsTab};
pub use share::ShareIntent;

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
    /// Bouton de la barre d'outils ou raccourci de la zone d'écriture
    /// (F195, F196), avec la sélection du brouillon à ce moment, en octets ;
    /// sans effet dans un canal sans mise en forme (F200).
    Format(FormatButton, Range<usize>),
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
    /// Saute à un message d'un canal du serveur affiché (F214) : le canal
    /// s'ouvre s'il ne l'était pas, le fil se place sur le message et le
    /// met en évidence ; s'il n'est pas chargé, les messages qui
    /// l'entourent sont demandés. Un message inconnu ou illisible laisse
    /// le fil où il est, avec un message court. Sert au message cité, aux
    /// épinglés et à la recherche.
    JumpToMessage(ChannelId, MessageId),
    /// Charge la page suivante d'un fil placé sur un message ancien (F32,
    /// F214).
    LoadNewer,
    /// « Revenir aux derniers messages » (F214).
    BackToLatest,
    /// Le fil du chat affiché est en bas, ou non, d'après l'interface
    /// (F35, F214) : après chaque défilement demandé, et quand cela change.
    /// Un rapport d'avant le dernier défilement demandé est ignoré.
    ThreadScrolled(ScrollReport),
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
    /// Emojis et réactions (F203 à F210).
    React(ReactIntent),
    /// Messages épinglés du canal affiché (F217, F218).
    Pins(PinIntent),
    /// Réponses : « Répondre », annulation de la bande, case de F216
    /// (F211, F216).
    Reply(ReplyIntent),
    /// Recherche dans les messages du serveur affiché (F220, F222).
    Search(SearchIntent),
    /// Menu of a message (F226).
    MessageMenu(MessageMenuIntent),
}
