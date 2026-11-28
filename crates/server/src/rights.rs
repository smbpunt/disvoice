//! Vérification des droits : le seul endroit qui décide si un rôle peut
//! faire une action (tableau des rôles de la spec), y compris sur les
//! messages selon qu'ils sont ceux de l'appelant ou d'un autre, qui voit un
//! canal réservé aux admins (F73, F74) et quel message un utilisateur peut
//! lire selon l'historique du canal (F54, F55).

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelInfo, ErrorCode, HistoryMode, MessageId, Role, UserId,
};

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
    /// leur débit, leur historique et leur accès.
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
            | Action::DeleteMessage(_) => ErrorCode::Forbidden,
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
/// jamais (F54, F55).
pub(crate) fn can_read_message(viewer: Viewer, policy: ChannelPolicy, message: MessageId) -> bool {
    if !can_see_channel(viewer.role, policy.audience) {
        return false;
    }
    match policy.history {
        HistoryMode::Full => true,
        HistoryMode::SinceJoin => viewer.history_floor.admits(message),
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

/// Disposition telle qu'un rôle la voit : sans les canaux qui lui sont
/// cachés, ni les catégories qui ne contiennent que de tels canaux (F74).
/// Une catégorie vide reste visible.
pub(crate) fn visible_layout(role: Role, layout: &Layout) -> Layout {
    let channels: Vec<ChannelInfo> = layout
        .channels
        .iter()
        .filter(|channel| can_see_channel(role, channel.audience))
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

/// Canaux qu'un rôle voit dans une disposition.
pub(crate) fn visible_channels(role: Role, layout: &Layout) -> Vec<ChannelId> {
    visible_layout(role, layout)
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
        Action::ManageChannels
        | Action::Moderate
        | Action::ManageRoles
        | Action::ManageServer
        | Action::ManageConfig
        | Action::DeleteMessage(Ownership::Others) => role == Role::Admin,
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
