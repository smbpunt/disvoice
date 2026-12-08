//! Ce que l'interface affiche, déjà calculé : textes formatés, compteurs,
//! droits. L'interface n'a qu'à dessiner ces valeurs.

use disvoice_protocol::{ChannelId, MessageId, UserId};

use super::super::intent::{AdminIntent, Field, Intent};
use super::modal_types::ModalView;
use super::voice_types::{ParticipantIcon, VoiceIcon};
use crate::app::interface_prefs::Appearance;
use crate::app::monogram::Monogram;
use crate::i18n::{Lang, ServersLabel};
use crate::servers::ServerId;

/// Écran complet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppView {
    /// Serveurs ajoutés, dans l'ordre de la liste (F05). Plus lue par
    /// l'interface, qui montre [`MainView::Servers`] (F173) : vue gardée
    /// pour les tests du modèle et du moteur.
    pub servers: Vec<ServerItem>,
    /// Onglet ouvert de la barre du haut ; pas de barre du haut dans un
    /// serveur (F164, F165).
    pub tab: Option<super::NavTab>,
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

/// Serveur synchronisé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerView {
    /// Serveur.
    pub id: ServerId,
    /// Nom du serveur.
    pub name: String,
    /// Reconnexion en cours : l'état affiché peut être en retard.
    pub banner: Option<String>,
    /// Canaux par catégories (F10).
    pub groups: Vec<ChannelGroup>,
    /// Chat du canal affiché.
    pub chat: Option<ChatView>,
    /// Pseudo de l'utilisateur sur ce serveur.
    pub me: String,
    /// L'utilisateur est admin de ce serveur.
    pub admin: bool,
    /// Rôle en toutes lettres.
    pub role: String,
    /// Menu sur le nom du serveur (F65) : ses entrées quand il est ouvert.
    pub menu: Option<Vec<ServerMenuItem>>,
    /// Lien d'invitation du serveur (F104), dès que son empreinte est
    /// connue.
    pub invite: Option<String>,
}

/// Entrée du menu sur le nom du serveur (F65), selon le rôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerMenuItem {
    /// Copier le lien d'invitation (F104), pour tout membre : l'interface
    /// copie [`ServerView::invite`] puis transmet l'action.
    CopyInvite,
    /// Ouvrir le menu d'administration (F40), pour un admin.
    Administration,
    /// Saisir le jeton admin du premier démarrage (F42), pour un membre.
    AdminToken,
}

impl ServerMenuItem {
    /// Libellé de l'entrée dans la langue de l'interface (F188).
    pub fn text(self, lang: Lang) -> &'static str {
        ServersLabel::MenuItem(self).text(lang)
    }

    /// Action transmise quand l'entrée est choisie.
    pub fn intent(self) -> Intent {
        match self {
            ServerMenuItem::CopyInvite => Intent::InviteCopied,
            ServerMenuItem::Administration => Intent::Admin(AdminIntent::Open),
            ServerMenuItem::AdminToken => Intent::OpenAdminToken,
        }
    }
}

/// Catégorie et ses canaux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelGroup {
    /// Nom de la catégorie ; absent pour les canaux hors catégorie.
    pub name: Option<String>,
    /// Canaux, dans l'ordre.
    pub channels: Vec<ChannelItem>,
}

/// Type de canal (F11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKindView {
    /// Texte seul.
    Text,
    /// Vocal, avec son propre chat.
    Voice,
}

/// Canal de la liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelItem {
    /// Canal.
    pub id: ChannelId,
    /// Nom.
    pub name: String,
    /// Texte ou vocal.
    pub kind: ChannelKindView,
    /// Non-lus (F35), absent s'il n'y en a pas.
    pub unread: Option<String>,
    /// Non-lus qui me mentionnent (F115), à part du compteur.
    pub mentions: Option<String>,
    /// Canal affiché.
    pub selected: bool,
    /// Participants d'un canal vocal (F12), et qui parle (F25).
    pub participants: Vec<ParticipantView>,
    /// Canal vocal actif de l'utilisateur (F07).
    pub in_voice: bool,
    /// Partages d'écran en cours dans un canal vocal (F120).
    pub shares: Vec<super::ShareItemView>,
    /// Action d'un clic sur le canal : afficher un canal texte, rejoindre
    /// un canal vocal.
    pub action: Intent,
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
    /// Historique plus ancien (F32).
    pub history: HistoryView,
    /// Messages chargés, du plus ancien au plus récent.
    pub messages: Vec<MessageView>,
    /// Zone d'écriture.
    pub composer: ComposerView,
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
    /// Texte brut.
    pub body: String,
    /// Le même texte découpé, les mentions mises en évidence (F112).
    pub segments: Vec<TextSegment>,
    /// Le message me mentionne : il est surligné (F115).
    pub mentions_me: bool,
    /// Affiche « modifié ».
    pub edited: bool,
    /// Message de l'utilisateur.
    pub own: bool,
    /// L'utilisateur peut le modifier (F33).
    pub can_edit: bool,
    /// L'utilisateur peut le supprimer (F33, F34).
    pub can_delete: bool,
    /// En cours de modification dans la zone d'écriture.
    pub editing: bool,
}

/// Morceau du texte d'un message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSegment {
    /// Texte.
    pub text: String,
    /// `@pseudo` ou `@tous` retenu par le serveur (F112).
    pub mention: bool,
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
    /// Erreur de validation.
    pub error: Option<String>,
    /// Écriture possible (serveur connecté).
    pub enabled: bool,
    /// Pseudos proposés après `@` (F113) ; vide si la liste est fermée.
    /// Ouverte, l'interface transmet les flèches haut et bas.
    pub suggestions: Vec<SuggestionView>,
}
