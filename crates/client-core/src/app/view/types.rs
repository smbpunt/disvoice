//! Ce que l'interface affiche, déjà calculé : textes formatés, compteurs,
//! droits. L'interface n'a qu'à dessiner ces valeurs.

use std::sync::Arc;

use disvoice_protocol::{ChannelId, MessageId, UserId};

use super::super::composer::FormatButton;
use super::super::field_text::Rewrite;
use super::super::intent::{Field, Intent};
use super::super::thread::ScrollOrder;
use super::modal_types::ModalView;
use super::reactions::{ActionView, EmojiPickerView, ReactionsView};
use super::rich::RichText;
use super::server_types::{ChannelKindView, ChatCall, ServerView};
use super::voice_types::{CallStatus, ParticipantIcon, VoiceIcon};
use crate::app::interface_prefs::Appearance;
use crate::app::monogram::Monogram;
use crate::i18n::Lang;
use crate::servers::ServerId;

/// Écran complet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppView {
    /// Serveurs ajoutés, dans l'ordre de la liste (F05). Plus lue par
    /// l'interface, qui montre [`MainView::Servers`] (F173) : vue gardée
    /// pour les tests du modèle et du moteur.
    pub servers: Vec<ServerItem>,
    /// What the top row carries; it stands in for the title bar on every
    /// screen (F228): tabs outside a server (F164, F165), search bar in an
    /// open server (F220).
    pub title_bar: super::TitleBarView,
    /// My avatar on the right of the top row (R2), without action: the
    /// initials and tint of the greeting nickname (F167). Absent without a
    /// server or outside the tabs.
    pub me: Option<Monogram>,
    /// Partie principale : accueil, « Vos serveurs », ou canaux et chat du
    /// serveur affiché.
    pub main: MainView,
    /// Fenêtre bloquante ouverte par-dessus.
    pub modal: Option<ModalView>,
    /// Bandeau d'information (échec d'envoi…).
    pub notice: Option<String>,
    /// Champ qui doit avoir le focus : celui où Tab a mené, sinon le champ
    /// d'ouverture de la fenêtre, sinon la zone d'écriture.
    pub focus: Option<Field>,
    /// Numéro du dernier déplacement par Tab (F71) : l'interface donne le
    /// focus quand `focus` ou ce numéro change, même vers le même champ.
    pub focus_revision: u64,
    /// Canal vocal actif, tous serveurs confondus (F07).
    pub voice: Option<VoiceBarView>,
    /// Barre d'appel en bas de l'écran, tant qu'on est en vocal, réglages
    /// exclus (F166, F182).
    pub call: Option<super::CallBarView>,
    /// Boutons micro et casque (F21).
    pub controls: ControlsView,
    /// Partage d'écran émis et regardé (F117–F125).
    pub share: super::ShareView,
    /// Langue affichée (F186) : les vues de l'interface demandent leurs
    /// textes au module `i18n` dans cette langue.
    pub lang: Lang,
    /// Apparence à appliquer (F161, F162). Appliquée à partir de T47 : le
    /// client reste sombre jusque-là.
    pub appearance: Appearance,
}

/// État de la liaison vocale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceLinkView {
    /// Connexion au canal en cours.
    Connecting,
    /// L'audio passe.
    Connected,
    /// Liaison perdue, retour dans le canal en cours (F08).
    Reconnecting,
    /// La session vocale échoue à répétition alors que le serveur répond :
    /// audio injoignable, essais en arrière-plan.
    Unreachable,
}

/// Canal vocal actif, affiché quel que soit le serveur affiché (F07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceBarView {
    /// Serveur du canal.
    pub server: ServerId,
    /// Canal.
    pub channel: ChannelId,
    /// « salon / Chez nous ».
    pub place: String,
    /// État de la liaison.
    pub link: VoiceLinkView,
    /// État en toutes lettres.
    pub status: String,
}

/// Micro et casque (F21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlsView {
    /// Micro coupé (par le casque ou par un admin compris).
    pub mic_muted: bool,
    /// Micro coupé par un admin dans le vocal actif (F109) : rien ne part,
    /// quel que soit le bouton.
    pub server_muted: bool,
    /// Casque coupé.
    pub deafened: bool,
    /// Infobulle du bouton micro.
    pub mic_hint: String,
    /// Infobulle du bouton casque.
    pub deafen_hint: String,
    /// Icône du bouton micro (F139) : barrée dès que le micro est coupé,
    /// par le casque ou par un admin compris.
    pub mic_icon: VoiceIcon,
    /// Icône du bouton casque (F139).
    pub deafen_icon: VoiceIcon,
}

/// Participant d'un canal vocal (F12, F25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantView {
    /// Utilisateur.
    pub user: UserId,
    /// Pseudo.
    pub name: String,
    /// Initiales et teinte de son avatar (F160), tirées du pseudo.
    pub monogram: Monogram,
    /// Parle en ce moment (F25).
    pub speaking: bool,
    /// Micro coupé par un admin (F109), visible de tous.
    pub server_muted: bool,
    /// L'utilisateur lui-même.
    pub me: bool,
    /// Texte affiché : pseudo, suivi de « (vous) » pour soi (F141 : jamais
    /// le volume local).
    pub label: String,
    /// État micro/casque à droite du nom, dans l'ordre d'affichage (F140).
    pub icons: Vec<ParticipantIcon>,
    /// État affiché sous son nom dans la vue d'appel (F181).
    pub status: CallStatus,
}

/// État de connexion résumé, pour une pastille de couleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionBadge {
    /// Première connexion en cours.
    Connecting,
    /// Connecté.
    Online,
    /// Reconnexion en cours.
    Reconnecting,
    /// Arrêté.
    Offline,
}

/// Serveur ajouté, tel que le lisent les tests ; l'interface montre
/// [`LibraryCard`](super::LibraryCard).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerItem {
    /// Serveur.
    pub id: ServerId,
    /// Initiales et teinte de la tuile du serveur (F160), tirées de son
    /// nom (de son adresse avant la première connexion).
    pub monogram: Monogram,
    /// Nom du serveur, ou son adresse avant la première connexion.
    pub name: String,
    /// Pastille d'état.
    pub badge: ConnectionBadge,
    /// État en toutes lettres (infobulle).
    pub status: String,
    /// Non-lus de tout le serveur (F35), absent s'il n'y en a pas.
    pub unread: Option<String>,
    /// Non-lus du serveur qui me mentionnent (F115), à part du compteur.
    pub mentions: Option<String>,
    /// Le canal vocal actif est sur ce serveur (F07).
    pub in_voice: bool,
}

/// Partie principale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainView {
    /// Accueil sans serveur : inviter à en ajouter un (F150).
    Empty,
    /// Accueil (F150, F151, F153).
    Home(super::HomeView),
    /// Onglet « Vos serveurs » : favoris, dossiers, « Sans dossier » (F173).
    Servers(Box<super::LibraryView>),
    /// Serveur pas (encore) synchronisé, ou arrêté.
    Offline(OfflineView),
    /// Serveur synchronisé.
    Server(Box<ServerView>),
}

/// Serveur sans état à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineView {
    /// Serveur.
    pub server: ServerId,
    /// Nom ou adresse.
    pub title: String,
    /// État en toutes lettres.
    pub status: String,
    /// La connexion est arrêtée et peut être relancée.
    pub can_reconnect: bool,
}

/// Chat d'un canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatView {
    /// Canal.
    pub id: ChannelId,
    /// Nom du canal.
    pub title: String,
    /// Texte ou vocal.
    pub kind: ChannelKindView,
    /// Chat du salon vocal où l'on est, ou non (R7).
    pub call: ChatCall,
    /// Historique plus ancien (F32).
    pub history: HistoryView,
    /// Messages plus récents, sous ceux chargés (F214) : `Complete` quand
    /// les derniers messages sont chargés.
    pub newer: HistoryView,
    /// Messages chargés, du plus ancien au plus récent ; partagés, pour
    /// que la liste virtualisée de l'interface les lise sans copie.
    pub messages: Arc<[MessageView]>,
    /// « Revenir aux derniers messages » affiché : le fil n'est pas en bas
    /// des derniers messages (F214).
    pub back_to_latest: bool,
    /// Dernier défilement demandé, appliqué une fois par numéro (F214).
    pub scroll: Option<ScrollOrder>,
    /// La liste des épinglés est ouverte dans la colonne de droite : le
    /// bouton de l'en-tête la referme (F218).
    pub pins_open: bool,
    /// Zone d'écriture.
    pub composer: ComposerView,
    /// Sélecteur d'emojis ouvert (F203, F206).
    pub picker: Option<EmojiPickerView>,
}

/// Historique au-dessus des messages chargés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryView {
    /// Page en cours de chargement.
    Loading,
    /// Des messages plus anciens existent.
    More,
    /// Début du canal atteint.
    Complete,
}

/// Message (F31, F33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    /// Message.
    pub id: MessageId,
    /// Pseudo de l'auteur.
    pub author: String,
    /// Date et heure d'envoi.
    pub time: String,
    /// Texte brut, tel qu'écrit.
    pub body: String,
    /// Le même texte prêt à dessiner (F190 à F202) : mis en forme, ou brut
    /// si le canal est sans mise en forme (F200), avec ses liens, ses
    /// spoilers masqués ou révélés et ses mentions hors du code (F112,
    /// F198).
    pub text: RichText,
    /// Le message me mentionne, ou répond à un de mes messages si la case
    /// de F216 est cochée : il est surligné (F115, F215).
    pub mentions_me: bool,
    /// Ligne du message cité, si le message est une réponse (F212, F213).
    pub quote: Option<super::QuoteView>,
    /// Affiche « modifié ».
    pub edited: bool,
    /// Message de l'utilisateur.
    pub own: bool,
    /// Actions of the hover bar, before "…": the permitted actions that
    /// have a place in the bar, in menu order (F226). "Répondre" stays
    /// during the editing of a message, where it does nothing: hiding it
    /// would change every message of the thread at once.
    pub bar: Vec<super::MessageActionView>,
    /// Every permitted action, in menu order, while the menu of this
    /// message is open (F226, F227); `None` otherwise.
    pub menu: Option<Vec<super::MessageActionView>>,
    /// En cours de modification dans la zone d'écriture.
    pub editing: bool,
    /// Message visé par le dernier saut, mis en évidence (F214).
    pub focused: bool,
    /// Pastilles (F206 à F210).
    pub reactions: ReactionsView,
    /// Marque et lignes d'épinglage (F217, F219).
    pub pin: super::MessagePinView,
}

/// Pseudo proposé sous la zone d'écriture (F113).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionView {
    /// « @pseudo ».
    pub label: String,
    /// Choisi aux flèches : Entrée ou Tab le valide.
    pub selected: bool,
    /// Action d'un clic.
    pub intent: Intent,
}

/// Texte d'un champ et révision de sa dernière réécriture par le modèle :
/// l'interface reprend ce texte quand la révision dépasse celle qu'elle a
/// déjà appliquée.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldView {
    /// Texte.
    pub text: String,
    /// Révision.
    pub revision: u64,
    /// Place du curseur à reprendre avec le texte, en octets ; `None` : en
    /// fin de texte.
    pub cursor: Option<usize>,
    /// Autre bout de la sélection à reprendre avec le texte, en octets
    /// (après un bouton de mise en forme, F195) ; `None` : simple curseur.
    pub anchor: Option<usize>,
    /// Whether this rewrite starts the undo history afresh or is one undo
    /// step (F225).
    pub rewrite: Rewrite,
}

/// Bouton de la barre d'outils de la zone d'écriture (F195).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarButtonView {
    /// Bouton : l'interface le transmet avec la sélection du brouillon.
    pub button: FormatButton,
    /// Nom du bouton, en infobulle.
    pub label: String,
}

/// Zone d'écriture (F30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerView {
    /// Brouillon.
    pub draft: FieldView,
    /// Texte d'invite.
    pub placeholder: String,
    /// Caractères utilisés sur 2 000.
    pub counter: String,
    /// Limite dépassée.
    pub over_limit: bool,
    /// Modification d'un message en cours.
    pub editing: bool,
    /// Bande « Réponse à {pseudo} », si le brouillon répond à un message ;
    /// cachée pendant une modification (F211).
    pub reply: Option<super::ReplyBandView>,
    /// Erreur de validation.
    pub error: Option<String>,
    /// Écriture possible (serveur connecté).
    pub enabled: bool,
    /// Pseudos proposés après `@` (F113) ; vide si la liste est fermée.
    /// Ouverte, l'interface transmet les flèches haut et bas.
    pub suggestions: Vec<SuggestionView>,
    /// Barre d'outils au-dessus de la saisie (F195), pendant l'écriture
    /// comme pendant la modification d'un message ; vide dans un canal
    /// sans mise en forme (F200) ou hors ligne.
    pub toolbar: Vec<ToolbarButtonView>,
    /// Bouton emoji (F203), mise en forme ou non ; absent hors ligne.
    pub emoji: Option<ActionView>,
}
