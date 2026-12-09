//! Vérification des droits : le seul endroit qui décide si un rôle peut
//! faire une action (tableau des rôles de la spec), y compris sur les
//! messages selon qu'ils sont ceux de l'appelant ou d'un autre, qui voit un
//! canal réservé aux admins (F73, F74), quel message un utilisateur peut
//! lire selon l'historique du canal (F54, F55), qui modère le vocal et qui
//! partage son écran (F108 à F111, F119, F124), qui peut mentionner tout le
//! monde (F114), ce que voit un membre invité dans un canal réservé
//! (F110), ce qu'un lecteur voit du message cité par une réponse (F213)
//! et ce qu'un demandeur peut chercher (F223, `search`).

mod search;

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelInfo, ChatMessage, ErrorCode, HistoryMode, MessageId, Reply,
    Role, SharePolicy, UserId,
};

pub(crate) use search::{Searchable, search_in_channel, search_on_server};

use crate::server_info::Layout;

/// À qui appartient le message visé, du point de vue de l'appelant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// Message de l'appelant.
    Own,
    /// Message d'un autre utilisateur.
    Others,
}

impl Ownership {
    /// Propriété d'un message écrit par `author`, vue par `caller`.
    pub(crate) fn of(caller: UserId, author: UserId) -> Self {
        if caller == author {
            Ownership::Own
        } else {
            Ownership::Others
        }
    }
}

/// Plancher d'historique d'un utilisateur : le dernier message qui existait
/// à sa création. Les messages au-dessus sont postérieurs à son arrivée.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HistoryFloor(u64);

impl HistoryFloor {
    /// Plancher tel qu'en base : 0 si aucun message n'existait.
    pub(crate) fn new(last_message: u64) -> Self {
        Self(last_message)
    }

    /// Valeur à écrire en base.
    pub(crate) fn get(self) -> u64 {
        self.0
    }

    /// Ce message a-t-il été posté après l'arrivée de l'utilisateur ?
    pub(crate) fn admits(self, message: MessageId) -> bool {
        message.get() > self.0
    }
}

/// Ce qu'il faut savoir d'un utilisateur pour décider ce qu'il voit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Viewer {
    /// Rôle courant.
    pub(crate) role: Role,
    /// Plancher d'historique.
    pub(crate) history_floor: HistoryFloor,
    /// Canal réservé où un admin l'a déplacé (F110) : il en voit le vocal,
    /// pas le chat, tant qu'il y est.
    pub(crate) guest: Option<ChannelId>,
}

impl Viewer {
    /// Utilisateur sans invitation.
    pub(crate) fn new(role: Role, history_floor: HistoryFloor) -> Self {
        Self {
            role,
            history_floor,
            guest: None,
        }
    }
}

/// Réglages d'un canal qui décident de ce que chacun en voit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ChannelPolicy {
    /// Tous, ou réservé aux admins.
    pub(crate) audience: ChannelAudience,
    /// Historique complet ou depuis l'arrivée.
    pub(crate) history: HistoryMode,
}

impl ChannelPolicy {
    /// Politique d'un canal de la disposition.
    pub(crate) fn of(channel: &ChannelInfo) -> Self {
        Self {
            audience: channel.audience,
            history: channel.history,
        }
    }
}

/// Action soumise à autorisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Rejoindre ce canal vocal et y parler.
    UseVoice(ChannelPolicy),
    /// Lire l'historique de ce canal et y écrire.
    Chat(ChannelPolicy),
    /// Créer, renommer, déplacer, supprimer canaux et catégories, régler
    /// leur débit, leur historique, leur accès, leur droit de partager et
    /// leur mise en forme (F199).
    ManageChannels,
    /// Expulser, bannir ou débannir une identité (F41, F90).
    Moderate,
    /// Promouvoir ou rétrograder un admin.
    ManageRoles,
    /// Changer le nom ou le mot de passe du serveur.
    ManageServer,
    /// Lire, planifier et appliquer la configuration complète du serveur
    /// (F87 à F89).
    ManageConfig,
    /// Modifier un message (F33).
    EditMessage(Ownership),
    /// Supprimer un message (F33, F34).
    DeleteMessage(Ownership),
    /// Écrire ou lire le chat du canal réservé où l'on n'est qu'invité au
    /// vocal (F110) : refusé à tous.
    GuestChat,
    /// Couper le micro, déplacer ou sortir du vocal cet utilisateur (F108,
    /// F110, F111). Personne ne se modère soi-même : une cible coupée ne
    /// lève pas sa coupure.
    ModerateVoice(Ownership),
    /// Partager son écran dans un canal réglé ainsi (F119).
    Share(SharePolicy),
    /// Arrêter ce partage (F124).
    StopShare(Ownership),
    /// Mentionner tous les lecteurs d'un canal par `@tous` (F114).
    MentionEveryone,
    /// Retirer un emoji d'un message, pour tous ceux qui l'ont mis (F210).
    ClearReaction,
    /// Épingler ou désépingler un message (F217).
    Pin,
}

/// Action refusée pour ce rôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("action {action:?} interdite au rôle {role:?}")]
pub(crate) struct Denied {
    /// Rôle de l'utilisateur.
    pub(crate) role: Role,
    /// Action refusée.
    pub(crate) action: Action,
}

impl From<Denied> for ErrorCode {
    /// Un canal invisible n'existe pas pour l'appelant : `not_found`, pas
    /// `forbidden` (F74).
    fn from(denied: Denied) -> Self {
        match denied.action {
            Action::UseVoice(_) | Action::Chat(_) => ErrorCode::NotFound,
            Action::ManageChannels
            | Action::Moderate
            | Action::ManageRoles
            | Action::ManageServer
            | Action::ManageConfig
            | Action::EditMessage(_)
            | Action::DeleteMessage(_)
            | Action::GuestChat
            | Action::ModerateVoice(_)
            | Action::Share(_)
            | Action::StopShare(_)
            | Action::MentionEveryone
            | Action::ClearReaction
            | Action::Pin => ErrorCode::Forbidden,
        }
    }
}

/// Un utilisateur de ce rôle voit-il un canal de cette audience (F74) ?
pub(crate) fn can_see_channel(role: Role, audience: ChannelAudience) -> bool {
    match audience {
        ChannelAudience::Everyone => true,
        ChannelAudience::Admins => role == Role::Admin,
    }
}

/// `viewer` peut-il lire ce message d'un canal réglé par `policy` ? En
/// « depuis l'arrivée », un message antérieur à son arrivée ne l'atteint
/// jamais (F54, F55) ; l'invité du vocal d'un canal réservé n'en lit aucun
/// (F110). Une requête qui vise un message illisible par son identifiant
/// (réagir, épingler, modifier…) répond `not_found`, invité compris, comme
/// pour un identifiant inconnu : sinon la différence avec `forbidden`
/// dirait quels identifiants existent.
pub(crate) fn can_read_message(viewer: Viewer, policy: ChannelPolicy, message: MessageId) -> bool {
    if !can_read_chat(viewer, policy) {
        return false;
    }
    match policy.history {
        HistoryMode::Full => true,
        HistoryMode::SinceJoin => viewer.history_floor.admits(message),
    }
}

/// Message cité par une réponse tel que `viewer` le voit (F212, F213) : la
/// réponse est dans le même canal que le message cité, réglé par `policy`.
/// Son texte et son auteur ne partent que vers un lecteur qui peut le lire ;
/// sinon (antérieur à son arrivée, F55), il est `unavailable`, comme un
/// message supprimé.
pub(crate) fn quote_for(viewer: Viewer, policy: ChannelPolicy, quote: Reply) -> Reply {
    match quote {
        Reply::Available { message_id, .. } if !can_read_message(viewer, policy, message_id) => {
            Reply::Unavailable
        }
        Reply::Available { .. } | Reply::Unavailable => quote,
    }
}

/// `message`, lisible par `viewer`, avec la variante du message cité choisie
/// pour lui (`quote_for`). Tout `ChatMessage` envoyé à un lecteur passe par
/// ici.
pub(crate) fn message_for(
    viewer: Viewer,
    policy: ChannelPolicy,
    message: ChatMessage,
) -> ChatMessage {
    ChatMessage {
        reply: message.reply.map(|quote| quote_for(viewer, policy, quote)),
        ..message
    }
}

/// Premier message lisible d'un canal : les plus anciens sont cachés par
/// le plancher en « depuis l'arrivée » (F54). `None` : tout est lisible.
pub(crate) fn readable_floor(viewer: Viewer, policy: ChannelPolicy) -> Option<HistoryFloor> {
    match policy.history {
        HistoryMode::Full => None,
        HistoryMode::SinceJoin => Some(viewer.history_floor),
    }
}

/// `viewer` voit-il ce canal dans la disposition, avec ses présences
/// vocales et ses partages ? Un membre invité voit le canal réservé où il
/// a été déplacé (F110).
pub(crate) fn can_see_voice(viewer: Viewer, channel: ChannelId, audience: ChannelAudience) -> bool {
    can_see_channel(viewer.role, audience) || viewer.guest == Some(channel)
}

/// Invitation d'un utilisateur de ce rôle déplacé dans ce canal (F110) :
/// un membre dans un canal réservé y est invité, un admin n'en a pas
/// besoin.
pub(crate) fn guest_seat(
    role: Role,
    channel: ChannelId,
    audience: ChannelAudience,
) -> Option<ChannelId> {
    (!can_see_channel(role, audience)).then_some(channel)
}

/// `viewer` lit-il le chat (et les non-lus) de ce canal ? Un invité du
/// vocal d'un canal réservé n'en lit pas le chat (F110).
pub(crate) fn can_read_chat(viewer: Viewer, policy: ChannelPolicy) -> bool {
    can_see_channel(viewer.role, policy.audience)
}

/// Action de chat de `viewer` dans ce canal : celle d'un invité du vocal
/// (refusée par `forbidden`) ou celle de tout le monde. Ne sert qu'aux
/// requêtes qui nomment le canal, que l'invité connaît déjà ; celles qui
/// visent un message passent par `can_read_message`.
pub(crate) fn chat_action(viewer: Viewer, channel: ChannelId, policy: ChannelPolicy) -> Action {
    if viewer.guest == Some(channel) && !can_read_chat(viewer, policy) {
        Action::GuestChat
    } else {
        Action::Chat(policy)
    }
}

/// Disposition telle qu'un utilisateur la voit : sans les canaux qui lui
/// sont cachés, ni les catégories qui ne contiennent que de tels canaux
/// (F74). Une catégorie vide reste visible ; le canal où il est invité
/// reste visible (F110).
pub(crate) fn visible_layout(viewer: Viewer, layout: &Layout) -> Layout {
    let channels: Vec<ChannelInfo> = layout
        .channels
        .iter()
        .filter(|channel| can_see_voice(viewer, channel.id, channel.audience))
        .cloned()
        .collect();
    let categories = layout
        .categories
        .iter()
        .filter(|category| {
            let in_category = |channel: &&ChannelInfo| channel.category_id == Some(category.id);
            let all_hidden = layout.channels.iter().any(|channel| in_category(&channel))
                && !channels.iter().any(|channel| in_category(&channel));
            !all_hidden
        })
        .cloned()
        .collect();
    Layout {
        categories,
        channels,
    }
}

/// Canaux qu'un utilisateur voit dans une disposition.
pub(crate) fn visible_channels(viewer: Viewer, layout: &Layout) -> Vec<ChannelId> {
    visible_layout(viewer, layout)
        .channels
        .iter()
        .map(|channel| channel.id)
        .collect()
}

/// Le rôle `role` peut-il faire `action` ?
pub(crate) fn is_allowed(role: Role, action: Action) -> bool {
    match action {
        Action::UseVoice(policy) | Action::Chat(policy) => can_see_channel(role, policy.audience),
        Action::EditMessage(Ownership::Own) | Action::DeleteMessage(Ownership::Own) => true,
        // Personne ne modifie le message d'un autre, pas même un admin.
        Action::EditMessage(Ownership::Others) => false,
        Action::GuestChat | Action::ModerateVoice(Ownership::Own) => false,
        Action::Share(policy) => match policy {
            SharePolicy::Everyone => true,
            SharePolicy::Admins => role == Role::Admin,
            SharePolicy::Nobody => false,
        },
        Action::StopShare(Ownership::Own) => true,
        Action::ManageChannels
        | Action::Moderate
        | Action::ManageRoles
        | Action::ManageServer
        | Action::ManageConfig
        | Action::DeleteMessage(Ownership::Others)
        | Action::ModerateVoice(Ownership::Others)
        | Action::StopShare(Ownership::Others)
        | Action::MentionEveryone
        | Action::ClearReaction
        | Action::Pin => role == Role::Admin,
    }
}

/// Autorise l'action ou renvoie le refus.
pub(crate) fn authorize(role: Role, action: Action) -> Result<(), Denied> {
    if is_allowed(role, action) {
        Ok(())
    } else {
        Err(Denied { role, action })
    }
}

/// Autorise `caller`, de rôle `role`, à modérer le vocal de `target`
/// (F108, F110, F111).
pub(crate) fn authorize_voice_moderation(
    role: Role,
    caller: UserId,
    target: UserId,
) -> Result<(), Denied> {
    authorize(role, Action::ModerateVoice(Ownership::of(caller, target)))
}

/// Autorise une action sur un message écrit par `author`.
pub(crate) fn authorize_on_message(
    role: Role,
    caller: UserId,
    author: UserId,
    action: fn(Ownership) -> Action,
) -> Result<(), Denied> {
    authorize(role, action(Ownership::of(caller, author)))
}

#[cfg(test)]
mod tests;
