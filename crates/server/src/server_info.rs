//! Réglages et disposition du serveur tels qu'envoyés aux clients.

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelInfo, OnlineUser, Role, ServerName, ServerSnapshot, UnreadCount,
    VoiceState,
};

use crate::auth::password::{self, PasswordDigest};
use crate::config::MaxUsers;
use crate::rights;
use crate::storage::StoreError;

/// Réglages modifiables du serveur, tels qu'en base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSettings {
    /// Nom du serveur.
    pub(crate) name: ServerName,
    /// Mot de passe haché ; `None` pour un serveur public.
    pub(crate) password: Option<PasswordDigest>,
    /// Nombre maximum d'utilisateurs connectés, relu à chaque connexion.
    pub(crate) max_users: MaxUsers,
    /// Débit des nouveaux canaux vocaux.
    pub(crate) default_bitrate: Bitrate,
}

/// Catégories et canaux, triés pour l'affichage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Catégories par position.
    pub(crate) categories: Vec<CategoryInfo>,
    /// Canaux par catégorie (hors catégorie d'abord) puis position.
    pub(crate) channels: Vec<ChannelInfo>,
}

/// Lecture des réglages du serveur.
pub(crate) trait SettingsStore {
    /// Réglages courants.
    fn server_settings(&self) -> Result<ServerSettings, StoreError>;
}

/// Lecture de la disposition des canaux.
pub(crate) trait LayoutStore {
    /// Disposition courante.
    fn layout(&self) -> Result<Layout, StoreError>;
}

/// Tout l'état du serveur, avant filtrage selon ce que voit une session.
#[derive(Debug, Clone)]
pub(crate) struct ServerView {
    /// Réglages.
    pub(crate) settings: ServerSettings,
    /// Disposition complète.
    pub(crate) layout: Layout,
    /// Utilisateurs en ligne.
    pub(crate) users: Vec<OnlineUser>,
    /// Présences dans tous les canaux vocaux.
    pub(crate) voice_states: Vec<VoiceState>,
    /// Non-lus de la session, tous canaux confondus.
    pub(crate) unread: Vec<UnreadCount>,
}

/// État envoyé dans `welcome` et `view_refreshed` : seuls les canaux que
/// `role` voit, avec leurs présences et leurs non-lus (F74).
pub(crate) fn snapshot(role: Role, view: ServerView) -> ServerSnapshot {
    let layout = rights::visible_layout(role, &view.layout);
    let visible = |channel| layout.channels.iter().any(|known| known.id == channel);
    let voice_states = view
        .voice_states
        .into_iter()
        .filter(|state| visible(state.channel_id))
        .collect();
    let unread = view
        .unread
        .into_iter()
        .filter(|count| visible(count.channel_id))
        .collect();
    ServerSnapshot {
        name: view.settings.name.clone(),
        access: password::access(view.settings.password.as_ref()),
        default_bitrate: view.settings.default_bitrate,
        categories: layout.categories,
        channels: layout.channels,
        users: view.users,
        voice_states,
        unread,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{
        ChannelAudience, ChannelId, ChannelKind, ChannelName, HistoryMode, Position, UserId,
    };

    #[test]
    fn hidden_channels_vanish_with_their_presences_and_unread() {
        let channel = |id: u64, audience| ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history: HistoryMode::SinceJoin,
            audience,
        };
        let (public, reserved) = (ChannelId::new(1).unwrap(), ChannelId::new(2).unwrap());
        let view = ServerView {
            settings: ServerSettings {
                name: ServerName::new("s").unwrap(),
                password: None,
                max_users: MaxUsers::DEFAULT,
                default_bitrate: Bitrate::DEFAULT,
            },
            layout: Layout {
                categories: Vec::new(),
                channels: vec![
                    channel(1, ChannelAudience::Everyone),
                    channel(2, ChannelAudience::Admins),
                ],
            },
            users: Vec::new(),
            voice_states: [public, reserved]
                .map(|channel_id| VoiceState {
                    user_id: UserId::new(1).unwrap(),
                    channel_id,
                })
                .to_vec(),
            unread: [public, reserved]
                .map(|channel_id| UnreadCount {
                    channel_id,
                    count: 1,
                })
                .to_vec(),
        };
        let member = snapshot(Role::Member, view.clone());
        assert_eq!(member.channels.len(), 1);
        assert_eq!(member.voice_states.len(), 1);
        assert_eq!(
            member.unread[..],
            [UnreadCount {
                channel_id: public,
                count: 1
            }]
        );
        let admin = snapshot(Role::Admin, view);
        assert_eq!(admin.channels.len(), 2);
        assert_eq!(admin.voice_states.len(), 2);
        assert_eq!(admin.unread.len(), 2);
    }
}
