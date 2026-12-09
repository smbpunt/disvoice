//! Réglages et disposition du serveur tels qu'envoyés aux clients.

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelInfo, ChannelKind, OnlineUser, ServerName, ServerSnapshot,
    ShareInfo, SharePolicy, UnreadCount, VideoBitrate, VoiceState,
};

use crate::auth::password::{self, PasswordDigest};
use crate::config::MaxUsers;
use crate::rights::{self, Viewer};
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
    /// Plafond de débit d'un partage d'écran (F125).
    pub(crate) share_max_bitrate: VideoBitrate,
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
    /// Partages d'écran en cours, tous canaux confondus.
    pub(crate) shares: Vec<ShareInfo>,
    /// Non-lus de la session, tous canaux confondus.
    pub(crate) unread: Vec<UnreadCount>,
}

/// État envoyé dans `welcome` et `view_refreshed` : seuls les canaux que
/// `viewer` voit, avec leurs présences et leurs partages (F74), et les
/// non-lus des seuls canaux dont il lit le chat : un invité voit le vocal
/// d'un canal réservé, pas son chat (F110).
pub(crate) fn snapshot(viewer: Viewer, view: ServerView) -> ServerSnapshot {
    let layout = rights::visible_layout(viewer, &view.layout);
    let visible = |channel| layout.channels.iter().any(|known| known.id == channel);
    let readable = |channel| {
        layout.channels.iter().any(|known| {
            known.id == channel && rights::can_read_chat(viewer, rights::ChannelPolicy::of(known))
        })
    };
    let voice_states = view
        .voice_states
        .into_iter()
        .filter(|state| visible(state.channel_id))
        .collect();
    let shares = view
        .shares
        .into_iter()
        .filter(|share| visible(share.channel_id))
        .collect();
    let unread = view
        .unread
        .into_iter()
        .filter(|count| readable(count.channel_id))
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
        shares,
        share_max_bitrate: view.settings.share_max_bitrate,
    }
}

/// Droit de partager d'un canal vocal ; un canal texte ne partage pas.
pub(crate) fn share_policy(kind: ChannelKind) -> SharePolicy {
    match kind {
        ChannelKind::Voice { share, .. } => share,
        ChannelKind::Text => SharePolicy::Nobody,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rights::HistoryFloor;
    use disvoice_protocol::{
        ChannelAudience, ChannelId, ChannelKind, ChannelName, HistoryMode, Position, Role,
        ServerMute, ShareAudio, ShareSource, UserId,
    };

    fn view() -> ServerView {
        let channel = |id: u64, audience| ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history: HistoryMode::SinceJoin,
            audience,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
        };
        let channels = [ChannelId::new(1).unwrap(), ChannelId::new(2).unwrap()];
        ServerView {
            settings: ServerSettings {
                name: ServerName::new("s").unwrap(),
                password: None,
                max_users: MaxUsers::DEFAULT,
                default_bitrate: Bitrate::DEFAULT,
                share_max_bitrate: VideoBitrate::DEFAULT,
            },
            layout: Layout {
                categories: Vec::new(),
                channels: vec![
                    channel(1, ChannelAudience::Everyone),
                    channel(2, ChannelAudience::Admins),
                ],
            },
            users: Vec::new(),
            voice_states: channels
                .map(|channel_id| VoiceState {
                    user_id: UserId::new(1).unwrap(),
                    channel_id,
                    server_mute: ServerMute::Unmuted,
                    self_voice: disvoice_protocol::SelfVoice::Open,
                })
                .to_vec(),
            shares: channels
                .map(|channel_id| ShareInfo {
                    user_id: UserId::new(1).unwrap(),
                    channel_id,
                    source: ShareSource::Window,
                    audio: ShareAudio::Silent,
                })
                .to_vec(),
            unread: channels
                .map(|channel_id| UnreadCount {
                    channel_id,
                    count: 1,
                    mentions: 0,
                    everyone_mentions: 0,
                    replies: 0,
                })
                .to_vec(),
        }
    }

    fn viewer(role: Role) -> Viewer {
        Viewer::new(role, HistoryFloor::default())
    }

    #[test]
    fn hidden_channels_vanish_with_their_presences_shares_and_unread() {
        let public = ChannelId::new(1).unwrap();
        let member = snapshot(viewer(Role::Member), view());
        assert_eq!(member.channels.len(), 1);
        assert_eq!(member.voice_states.len(), 1);
        assert_eq!(member.shares.len(), 1);
        assert_eq!(
            member.unread[..],
            [UnreadCount {
                channel_id: public,
                count: 1,
                mentions: 0,
                everyone_mentions: 0,
                replies: 0,
            }]
        );
        let admin = snapshot(viewer(Role::Admin), view());
        assert_eq!(admin.channels.len(), 2);
        assert_eq!(admin.voice_states.len(), 2);
        assert_eq!(admin.shares.len(), 2);
        assert_eq!(admin.unread.len(), 2);
        assert_eq!(admin.share_max_bitrate, VideoBitrate::DEFAULT);
    }

    /// F110 : l'invité voit le canal réservé, ses présences et ses partages,
    /// pas ses non-lus.
    #[test]
    fn guest_sees_the_voice_of_its_channel_without_its_unread() {
        let guest = Viewer {
            guest: ChannelId::new(2).ok(),
            ..viewer(Role::Member)
        };
        let seen = snapshot(guest, view());
        assert_eq!(seen.channels.len(), 2);
        assert_eq!(seen.voice_states.len(), 2);
        assert_eq!(seen.shares.len(), 2);
        assert_eq!(seen.unread.len(), 1);
    }
}
