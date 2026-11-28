//! Ce que l'interface affiche, déjà calculé : textes formatés, compteurs,
//! droits. L'interface n'a qu'à dessiner ces valeurs.

use disvoice_protocol::{ChannelId, MessageId, UserId};

use super::super::intent::{AdminIntent, Field, Intent};
use super::panel_types::{AdminView, SettingsView, TokenView, UserCardView};
use crate::servers::ServerId;

/// Écran complet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppView {
    /// Barre latérale des serveurs, dans l'ordre de la liste (F05).
    pub servers: Vec<ServerItem>,
    /// Partie principale : canaux et chat du serveur affiché.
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
    /// Boutons micro et casque (F21).
    pub controls: ControlsView,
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
    /// Micro coupé (y compris par le casque).
    pub mic_muted: bool,
    /// Casque coupé.
    pub deafened: bool,
    /// Infobulle du bouton micro.
    pub mic_hint: String,
    /// Infobulle du bouton casque.
    pub deafen_hint: String,
}

/// Participant d'un canal vocal (F12, F25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantView {
    /// Utilisateur.
    pub user: UserId,
    /// Pseudo.
    pub name: String,
    /// Parle en ce moment (F25).
    pub speaking: bool,
    /// L'utilisateur lui-même.
    pub me: bool,
    /// Volume local s'il n'est pas de 100 % (F24).
    pub volume: Option<String>,
    /// Texte affiché : pseudo, « (vous) » ou volume local.
    pub label: String,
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

/// Serveur de la barre latérale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerItem {
    /// Serveur.
    pub id: ServerId,
    /// Une ou deux lettres pour l'icône.
    pub initials: String,
    /// Nom du serveur, ou son adresse avant la première connexion.
    pub name: String,
    /// Pastille d'état.
    pub badge: ConnectionBadge,
    /// État en toutes lettres (infobulle).
    pub status: String,
    /// Non-lus de tout le serveur (F35), absent s'il n'y en a pas.
    pub unread: Option<String>,
    /// Serveur affiché.
    pub selected: bool,
    /// Le canal vocal actif est sur ce serveur (F07).
    pub in_voice: bool,
}

/// Partie principale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainView {
    /// Aucun serveur : inviter à en ajouter un.
    Empty,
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
}

/// Entrée du menu sur le nom du serveur (F65), selon le rôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerMenuItem {
    /// Ouvrir le menu d'administration (F40), pour un admin.
    Administration,
    /// Saisir le jeton admin du premier démarrage (F42), pour un membre.
    AdminToken,
}

impl ServerMenuItem {
    /// Libellé de l'entrée.
    pub fn label(self) -> &'static str {
        match self {
            ServerMenuItem::Administration => "Administration",
            ServerMenuItem::AdminToken => "Jeton admin",
        }
    }

    /// Action transmise quand l'entrée est choisie.
    pub fn intent(self) -> Intent {
        match self {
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
    /// Canal affiché.
    pub selected: bool,
    /// Participants d'un canal vocal (F12), et qui parle (F25).
    pub participants: Vec<ParticipantView>,
    /// Canal vocal actif de l'utilisateur (F07).
    pub in_voice: bool,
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

/// Texte d'un champ et révision de sa dernière réécriture par le modèle :
/// l'interface reprend ce texte quand la révision dépasse celle qu'elle a
/// déjà appliquée.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldView {
    /// Texte.
    pub text: String,
    /// Révision.
    pub revision: u64,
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
}

/// Fenêtre bloquante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalView {
    /// Formulaire d'ajout d'un serveur (F01).
    AddServer(AddServerView),
    /// Alerte : le certificat du serveur a changé.
    Fingerprint(FingerprintView),
    /// Mot de passe du serveur redemandé.
    Password(PasswordView),
    /// Retrait d'un serveur à confirmer (F70).
    RemoveServer(RemoveServerView),
    /// Page de réglages à onglets, en plein écran (F61).
    Settings(Box<SettingsView>),
    /// Menu d'administration (F13, F26, F40, F41).
    Admin(Box<AdminView>),
    /// Jeton admin du premier démarrage (F42).
    AdminToken(TokenView),
    /// Fiche d'un utilisateur : volume local (F24).
    User(UserCardView),
}

/// Formulaire d'ajout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddServerView {
    /// Hôte.
    pub host: FieldView,
    /// Port.
    pub port: FieldView,
    /// Pseudo.
    pub nickname: FieldView,
    /// Mot de passe facultatif.
    pub password: FieldView,
    /// Erreur sous l'hôte.
    pub host_error: Option<String>,
    /// Erreur sous le port.
    pub port_error: Option<String>,
    /// Erreur sous le pseudo.
    pub nickname_error: Option<String>,
    /// Erreur sous le mot de passe.
    pub password_error: Option<String>,
    /// Refus du serveur ou échec de connexion.
    pub error: Option<String>,
    /// Connexion en cours : saisie verrouillée.
    pub busy: bool,
}

/// Alerte d'empreinte, à la SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintView {
    /// Adresse du serveur.
    pub address: String,
    /// Empreinte mémorisée à la première connexion.
    pub expected: String,
    /// Empreinte présentée maintenant.
    pub presented: String,
}

/// Mot de passe redemandé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordView {
    /// Adresse du serveur.
    pub address: String,
    /// Pourquoi il est demandé : aucun mot de passe saisi (F66), ou faux.
    pub reason: String,
    /// Mot de passe.
    pub password: FieldView,
    /// Erreur de saisie.
    pub error: Option<String>,
}

/// Retrait d'un serveur à confirmer (F70).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveServerView {
    /// Question posée.
    pub question: String,
}
