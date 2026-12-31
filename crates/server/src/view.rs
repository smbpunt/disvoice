//! What each session sees of the server, and its live tracking (F74, F75):
//! full state for `welcome` and `view_refreshed`, and who receives it after a
//! change of role or of channels. The decisions come from `rights`; this
//! module assembles and notifies. What a change takes away was already applied
//! when its write published the new rights (`storage::publication`).

use disvoice_protocol::{
    ChannelId, ChannelInfo, ErrorCode, OnlineUser, ServerMessage, ServerSnapshot, UserId,
};

use crate::hub::{Repeated, StateSent};
use crate::layout::Applied;
use crate::net::{Context, internal};
use crate::playback::Deck;
use crate::profile::MemberCounter;
use crate::rights::{self, Powers, RightsRevision, Viewer};
use crate::roles::RolesReader;
use crate::server_info::{self, Layout, LayoutStore, ServerView, SettingsStore};
use crate::server_photo::ServerPhotoReader;
use crate::server_theme::ServerThemeReader;
use crate::storage::StoreError;

/// Server state as seen by `user`, `guest` of a reserved voice channel or not,
/// for `welcome` and `view_refreshed`; what they may do is read with it: a
/// state is never filtered by the rights of before.
pub(crate) async fn snapshot_for(
    context: &Context,
    (user, guest): (UserId, Option<ChannelId>),
    users: Vec<OnlineUser>,
) -> Result<ServerSnapshot, ErrorCode> {
    let (viewer, roles, settings, layout, member_count, photo, theme) = context
        .run(move |store| {
            let read = (
                store.viewer_now(user, guest)?,
                store.roles_now()?,
                store.server_settings()?,
                store.layout()?,
                store.member_count()?,
                store.server_photo()?.map(|photo| photo.id),
                store.server_theme_id()?,
            );
            Ok::<_, StoreError>(read)
        })
        .await?;
    let voice = context.voice.snapshot().await.map_err(internal)?;
    let unread = crate::chat::unread_for(context, user, viewer.history_floor).await?;
    let conversation_unread = crate::direct::unread_for(context, user).await?;
    let direct_peers = crate::direct::peers_for(context, user).await?;
    // Read last: the clocks they carry run from this instant.
    let playbacks = context.playback.playing().await.map_err(internal)?;
    let mut seats = voice.states.iter();
    let seat = seats.find(|state| state.user_id == user);
    let view = ServerView {
        settings,
        program: context.music.presence(),
        layout,
        roles: roles.view_for(user).map_err(internal)?,
        photo,
        theme,
        users,
        seat: seat.map(|state| state.channel_id),
        voice_states: voice.states,
        shares: voice.shares,
        webcams: voice.webcams,
        playbacks,
        unread,
        conversation_unread,
        direct_peers,
        alert: crate::files::current_alert(context),
        member_count,
    };
    Ok(server_info::snapshot(viewer, view))
}

/// Sends `view_refreshed` to `user` if online: what they are allowed
/// to see has changed. The users are those they see (F286). Gathered and
/// sent in the turn of the announcements, for an older setting not to follow
/// the announcement of a newer one (F438, F474, F506). Who watches the shares
/// (F460) and who speaks in their channel (F171) follow. Rights changed
/// meanwhile were told first: the state is then gathered again, not to undo
/// them.
///
/// Offline, nothing is sent but all is gathered the same, from the same
/// history floor: the admin who changes the role of an invisible member
/// would otherwise wait longer, or less, for their answer than for an
/// offline one (F586).
pub(crate) async fn refresh(context: &Context, user: UserId) -> Result<(), ErrorCode> {
    let playing = loop {
        if let Some(playing) = refresh_once(context, user).await? {
            break playing;
        }
    };
    // This state replaces what the client knew, and what plays may have
    // changed, or stopped, since it was gathered.
    let told = context.playback.tell_all(user, playing);
    told.map_err(internal)?;
    context.voice.catch_up(user).await.map_err(internal)
}

/// Gathers the state and sends it: what plays in it, or `None` if the rights
/// changed meanwhile, and nothing was sent.
async fn refresh_once(context: &Context, user: UserId) -> Result<Option<Vec<Deck>>, ErrorCode> {
    let gather = async {
        let since = context.hub.rights_revision().await.map_err(internal)?;
        let session = context.hub.session_of(user).await.map_err(internal)?;
        let guest = session.as_ref().and_then(|session| session.guest);
        let users = context.hub.users_for(user).await.map_err(internal)?;
        let server = snapshot_for(context, (user, guest), users).await?;
        Ok((since, session.map(|_| server)))
    };
    let send = async |(since, server): (RightsRevision, Option<ServerSnapshot>)| {
        let playing = server.iter().flat_map(|server| &server.playbacks);
        let playing = playing.map(|one| Deck {
            channel: one.channel_id,
            media: one.media,
        });
        let playing = playing.collect();
        let message = server.map(|server| ServerMessage::ViewRefreshed { server });
        let sent = context.hub.send_state(user, since, message).await;
        Ok(match sent.map_err(internal)? {
            StateSent::Current => Some(playing),
            StateSent::Outdated => None,
        })
    };
    context.announcements.in_turn(gather, send).await
}

/// Did a written change move anything? The table tells only what differs
/// (`hub::Roster::follow`): the rest is told again by whoever asked for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    /// The new rights were published, and told.
    Changed,
    /// Nothing differs.
    Unchanged,
}

impl Effect {
    /// Effect of replacing `before` by `after`.
    pub(crate) fn of<T: PartialEq>(before: &T, after: &T) -> Self {
        if before == after {
            Self::Unchanged
        } else {
            Self::Changed
        }
    }
}

/// What follows a role given to `user` or taken back (F594, admin token), whose
/// write already published the new rights: `member_roles_changed`, then whoever
/// lost a right lost their priority (F429), left a reserved voice channel and
/// lost what they may no longer share or launch (F119, F541). The target
/// receives `view_refreshed` (F75), and those who list the members
/// `members_changed`, even if the rest failed: the role is written (F584).
pub(crate) async fn follow_role(
    context: &Context,
    user: UserId,
    effect: Effect,
) -> Result<(), ErrorCode> {
    if effect == Effect::Unchanged {
        let told = context.hub.repeat(Repeated::Role(user)).await;
        told.map_err(internal)?;
    }
    let refreshed = refresh(context, user).await;
    crate::members::changed(context).await?;
    refreshed
}

/// What follows a change of the roles themselves, whose write already published
/// the new rights: those of `changed`, whose rights on the server are not what
/// they were, receive `view_refreshed` if they are connected, and those who
/// list the members `members_changed`.
pub(crate) async fn follow_roles(context: &Context, changed: &[UserId]) -> Result<(), ErrorCode> {
    let refreshed = refresh_all(context, changed).await;
    crate::members::changed(context).await?;
    refreshed
}

async fn refresh_all(context: &Context, users: &[UserId]) -> Result<(), ErrorCode> {
    for session in context.hub.sessions().await.map_err(internal)? {
        let user = session.user.user_id;
        if users.contains(&user) {
            refresh(context, user).await?;
        }
    }
    Ok(())
}

/// What follows a change of the channels, whose write already published the
/// new rights: `layout_changed` filtered for each, seats and videos freed. The
/// contents of the deleted channels are erased, then the sessions that gain
/// access to an existing channel (opened to everyone) receive
/// `view_refreshed`, but `moved`, whose roles changed too: they receive it with
/// their roles.
pub(crate) async fn follow_layout(
    context: &Context,
    applied: Applied,
    moved: &[UserId],
) -> Result<(), ErrorCode> {
    let Applied { before, after } = applied;
    if Effect::of(&before, &after) == Effect::Unchanged {
        let told = context.hub.repeat(Repeated::Layout).await;
        return told.map_err(internal);
    }
    let gone = |channel: &ChannelInfo| !after.channels.iter().any(|kept| kept.id == channel.id);
    if before.channels.iter().any(gone) {
        crate::files::collect(context).await;
    }
    for session in context.hub.sessions().await.map_err(internal)? {
        let user = session.user.user_id;
        if !moved.contains(&user) && gains_access(session.powers, &before, &after) {
            refresh(context, user).await?;
        }
    }
    Ok(())
}

/// Does someone with these powers now see a channel that already existed but was hidden from them?
fn gains_access(powers: Powers, before: &Layout, after: &Layout) -> bool {
    let viewer = Viewer::new(powers, Default::default());
    let seen_before = rights::visible_channels(viewer, before);
    rights::visible_channels(viewer, after)
        .iter()
        .any(|channel| {
            !seen_before.contains(channel) && before.channels.iter().any(|old| old.id == *channel)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{
        ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Position,
    };

    fn channel(id: u64, audience: ChannelAudience) -> ChannelInfo {
        ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history: HistoryMode::SinceJoin,
            audience,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::default(),
            keep_messages: disvoice_protocol::Retention::default(),
        }
    }

    fn layout(channels: Vec<ChannelInfo>) -> Layout {
        Layout {
            categories: Vec::new(),
            channels,
        }
    }

    #[test]
    fn only_a_channel_made_public_is_a_gain() {
        let reserved = layout(vec![channel(1, ChannelAudience::Admins)]);
        let public = layout(vec![channel(1, ChannelAudience::Everyone)]);
        assert!(gains_access(Powers::member(), &reserved, &public));
        assert!(!gains_access(Powers::admin(), &reserved, &public));
        assert!(!gains_access(Powers::member(), &public, &reserved));
        // A created channel arrives through `layout_changed`, without full state.
        let created = layout(vec![
            channel(1, ChannelAudience::Admins),
            channel(2, ChannelAudience::Everyone),
        ]);
        assert!(!gains_access(Powers::member(), &reserved, &created));
    }
}
