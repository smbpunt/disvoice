//! Un serveur à l'écran : son en-tête, ses salons par catégories, son menu
//! (F65, F180), et ce qu'affiche le centre (F181, F184).

use disvoice_protocol::ChannelId;

use super::super::intent::{AdminIntent, Intent};
use super::call_types::{CallView, MembersView};
use super::{ChatView, ParticipantView, ShareItemView};
use crate::app::monogram::Monogram;
use crate::i18n::{Lang, ServersLabel};
use crate::servers::ServerId;

/// Centre d'un serveur synchronisé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CenterView {
    /// Chat du canal affiché, salon vocal compris quand son chat a été
    /// ouvert (F184).
    Chat(ChatView),
    /// Vue d'appel : le canal affiché est le vocal où l'on est (F181).
    Call(CallView),
    /// Serveur sans canal.
    NoChannel,
}

/// Serveur synchronisé : salons à gauche (F180), chat ou vue d'appel au
/// centre (F181, F184), membres en ligne à droite (F183).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerView {
    /// Serveur.
    pub id: ServerId,
    /// Nom du serveur.
    pub name: String,
    /// Initiales et teinte de la tuile du serveur (F160, F180).
    pub monogram: Monogram,
    /// « {n} en ligne » (F180).
    pub online: String,
    /// Reconnexion en cours : l'état affiché peut être en retard.
    pub banner: Option<String>,
    /// Canaux par catégories (F10, F180).
    pub groups: Vec<ChannelGroup>,
    /// Ce que montre le centre : chat du canal affiché ou vue d'appel.
    pub center: CenterView,
    /// Colonne des membres en ligne (F183).
    pub members: MembersView,
    /// Pseudo de l'utilisateur sur ce serveur.
    pub me: String,
    /// Initiales et teinte de mon avatar, en bas des salons (F180).
    pub me_monogram: Monogram,
    /// « En vocal · {salon} » quand je suis en vocal sur ce serveur (F180).
    pub my_voice: Option<String>,
    /// Micro et casque réglables en bas des salons (F180) : hors appel
    /// seulement ; en appel, ils sont dans la barre d'appel (F182).
    pub mute_in_panel: bool,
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

impl ServerView {
    /// Chat affiché au centre, s'il y en a un (pas derrière la vue
    /// d'appel).
    pub fn chat(&self) -> Option<&ChatView> {
        match &self.center {
            CenterView::Chat(chat) => Some(chat),
            CenterView::Call(_) | CenterView::NoChannel => None,
        }
    }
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
    /// Retirer le serveur de la liste (F70), pour tous les rôles : la même
    /// confirmation que « Retirer ce serveur » de l'écran hors ligne.
    Remove,
}

impl ServerMenuItem {
    /// Libellé de l'entrée dans la langue de l'interface (F188).
    pub fn text(self, lang: Lang) -> &'static str {
        ServersLabel::MenuItem(self).text(lang)
    }

    /// Action transmise quand l'entrée est choisie dans le menu de
    /// `server`.
    pub fn intent(self, server: ServerId) -> Intent {
        match self {
            ServerMenuItem::CopyInvite => Intent::InviteCopied,
            ServerMenuItem::Administration => Intent::Admin(AdminIntent::Open),
            ServerMenuItem::AdminToken => Intent::OpenAdminToken,
            ServerMenuItem::Remove => Intent::RemoveServer(server),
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
    /// Nombre de participants d'un canal vocal (F180) ; rien pour un
    /// canal texte ni pour un salon vocal vide.
    pub count: Option<String>,
    /// Canal affiché.
    pub selected: bool,
    /// Participants d'un canal vocal (F12), et qui parle (F25).
    pub participants: Vec<ParticipantView>,
    /// Canal vocal actif de l'utilisateur (F07).
    pub in_voice: bool,
    /// Partages d'écran en cours dans un canal vocal (F120).
    pub shares: Vec<ShareItemView>,
    /// Action d'un clic sur le canal : afficher un canal texte, rejoindre
    /// un canal vocal.
    pub action: Intent,
}
