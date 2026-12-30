//! What each session sees of the server, and its live tracking (F74, F75):
//! full state for `welcome` and `view_refreshed`, leaving voice in a
//! channel that became invisible, stopping the videos (`videos`) and the
//! playbacks that are no longer allowed, role change. The decisions come from
//! `rights`; this module assembles and notifies.

mod videos;

use disvoice_protocol::{
    ChannelId, ChannelInfo, ErrorCode, OnlineUser, Role, ServerMessage, ServerSnapshot, UserId,
    VoiceLeaveReason, VoiceState,
};

use crate::hub::{LayoutRevision, OnlineSession};
use crate::layout::Applied;
use crate::moderation::UserDirectory;
use crate::net::{Context, internal};
use crate::playback::{self, Deck};
use crate::profile::MemberCounter;
use crate::rights::{self, Viewer};
use crate::server_info::{self, Layout, LayoutStore, ServerView, SettingsStore};
use crate::server_photo::ServerPhotoReader;
use crate::server_theme::ServerThemeReader;
use crate::storage::StoreError;
use crate::voice::{Eviction, priority_requests};
pub(crate) use videos::stop_unallowed_videos;

/// Server state as seen by `user`, for `welcome` and `view_refreshed`.
pub(crate) async fn snapshot_for(
    context: &Context,
    user: UserId,
    viewer: Viewer,
    users: Vec<OnlineUser>,
) -> Result<ServerSnapshot, ErrorCode> {
    let (settings, layout, member_count, photo, theme) = context
        .database
        .call(|store| {
            let read = (
                store.server_settings()?,
                store.layout()?,
                store.member_count()?,
                store.server_photo()?.map(|photo| photo.id),
                store.server_theme_id()?,
            );
            Ok::<_, StoreError>(read)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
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
/// (F460) and who speaks in their channel (F171) follow.
///
/// Offline, nothing is sent but all is gathered the same, from the same
/// history floor: the admin who changes the role of an invisible member
/// would otherwise wait longer, or less, for their answer than for an
/// offline one (F586).
pub(crate) async fn refresh(context: &Context, user: UserId) -> Result<(), ErrorCode> {
    let gather = async {
        let session = context.hub.session_of(user).await.map_err(internal)?;
        let known = context.database.call(move |store| store.user_by_id(user));
        let known = known.await.map_err(internal)?.map_err(internal)?;
        let floor = known.map(|known| known.history_floor).unwrap_or_default();
        let absent = Viewer::new(Role::Member, floor);
        let viewer = session.as_ref().map_or(absent, OnlineSession::viewer);
        let users = context.hub.users_for(user).await.map_err(internal)?;
        let server = snapshot_for(context, user, viewer, users).await?;
        Ok(session.map(|_| server))
    };
    let send = async |server: Option<ServerSnapshot>| {
        let Some(server) = server else {
            return Ok(Vec::new());
        };
        let playing = server.playbacks.iter().map(|one| Deck {
            channel: one.channel_id,
            media: one.media,
        });
        let playing = playing.collect();
        let message = ServerMessage::ViewRefreshed { server };
        let sent = context.hub.send_to(user, message).await;
        sent.map_err(internal).map(|()| playing)
    };
    let playing = context.announcements.in_turn(gather, send).await?;
    // This state replaces what the client knew, and what plays may have
    // changed, or stopped, since it was gathered.
    let told = context.playback.tell_all(user, playing);
    told.map_err(internal)?;
    context.voice.catch_up(user).await.map_err(internal)
}

/// Removes from voice those whose channel disappeared or became
/// invisible to them. Called once the registry is up to date (new layout or
/// new role): `voice_left` goes only to those who still see the
/// channel; the others already lost it with its presences.
async fn evict_unseen(context: &Context, layout: &Layout) -> Result<(), ErrorCode> {
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let states = context.voice.states().await.map_err(internal)?;
    let seats = unseen_seats(states, layout, &sessions);
    if seats.is_empty() {
        return Ok(());
    }
    context.voice.evict(seats).await
}

/// New role of `user` (promotion, demotion, admin token): the
/// registry immediately filters with the new role (`role_changed` broadcast),
/// a demoted admin loses their priority (F429),
/// a demoted admin leaves a reserved voice channel and loses what they may no
/// longer share or launch (F119, F541), then the target receives
/// `view_refreshed` (F75), and the admins `members_changed`, even if the
/// rest failed: the role is written (F584).
pub(crate) async fn change_role(
    context: &Context,
    user: UserId,
    role: Role,
) -> Result<(), ErrorCode> {
    let followed = follow_role(context, user, role).await;
    crate::members::changed(context).await?;
    followed
}

async fn follow_role(context: &Context, user: UserId, role: Role) -> Result<(), ErrorCode> {
    context.hub.set_role(user, role).await.map_err(internal)?;
    priority_requests::role_changed(context, user, role).await?;
    let layout = context
        .database
        .call(|store| store.layout())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    evict_unseen(context, &layout).await?;
    stop_unallowed_videos(context).await?;
    playback::stop_unallowed(context).await?;
    refresh(context, user).await
}

/// New layout, numbered in write order: the registry
/// takes it immediately (`layout_changed` filtered for each, following
/// broadcasts filtered by the new policy), then the seats of
/// channels that became invisible are freed and the sessions that gain
/// access to an existing channel receive `view_refreshed` (channel opened
/// to everyone).
pub(crate) async fn publish_layout(
    context: &Context,
    applied: Applied,
    revision: LayoutRevision,
) -> Result<(), ErrorCode> {
    let Applied { before, after } = applied;
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let gaining: Vec<UserId> = sessions
        .iter()
        .filter(|session| gains_access(session.user.role, &before, &after))
        .map(|session| session.user.user_id)
        .collect();
    context
        .hub
        .publish_layout(after.clone(), revision)
        .await
        .map_err(internal)?;
    let cleared = clear_unseen(context, &after).await;
    // A deleted channel took its messages, and their files, with it: they
    // are erased even if freeing the seats failed.
    let gone = |channel: &ChannelInfo| !after.channels.iter().any(|kept| kept.id == channel.id);
    if before.channels.iter().any(gone) {
        crate::files::collect(context).await;
    }
    cleared?;
    for user in gaining {
        refresh(context, user).await?;
    }
    Ok(())
}

/// Frees the seats, stops the videos and removes the entries of the playbacks
/// that the new layout forbids.
async fn clear_unseen(context: &Context, after: &Layout) -> Result<(), ErrorCode> {
    evict_unseen(context, after).await?;
    stop_unallowed_videos(context).await?;
    playback::stop_unallowed(context).await
}

/// Voice seats to free: their channel no longer exists (`deleted`) or
/// is no longer visible to their occupant, invitation included (F110,
/// `restricted`). An occupant unknown to the registry (session being
/// closed) is treated as a member without an invitation.
fn unseen_seats(
    states: Vec<VoiceState>,
    layout: &Layout,
    sessions: &[OnlineSession],
) -> Vec<Eviction> {
    states
        .into_iter()
        .filter_map(|state| {
            let viewer = sessions
                .iter()
                .find(|session| session.user.user_id == state.user_id)
                .map_or(Viewer::new(Role::Member, Default::default()), |session| {
                    session.viewer()
                });
            if rights::visible_channels(viewer, layout).contains(&state.channel_id) {
                return None;
            }
            Some(Eviction {
                user: state.user_id,
                channel: state.channel_id,
                reason: lost_seat_reason(layout, state.channel_id),
            })
        })
        .collect()
}

/// Reason for leaving a seat that became inaccessible (F136): vanished
/// channel (`deleted`) or hidden from its occupant (`restricted`).
pub(crate) fn lost_seat_reason(layout: &Layout, channel: ChannelId) -> VoiceLeaveReason {
    if layout.channels.iter().any(|known| known.id == channel) {
        VoiceLeaveReason::Restricted
    } else {
        VoiceLeaveReason::Deleted
    }
}

/// Does `role` now see a channel that already existed but was hidden from them?
fn gains_access(role: Role, before: &Layout, after: &Layout) -> bool {
    let viewer = Viewer::new(role, Default::default());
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
    use crate::rights::HistoryFloor;
    use disvoice_protocol::{
        ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Nickname,
        Position,
    };

    pub(super) fn channel(id: u64, audience: ChannelAudience) -> ChannelInfo {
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

    pub(super) fn layout(channels: Vec<ChannelInfo>) -> Layout {
        Layout {
            categories: Vec::new(),
            channels,
        }
    }

    pub(super) fn session(id: u64, role: Role) -> OnlineSession {
        let user = OnlineUser {
            user_id: UserId::new(id).unwrap(),
            nickname: Nickname::new(format!("u{id}")).unwrap(),
            role,
            status: disvoice_protocol::Status::Online,
            avatar: None,
        };
        OnlineSession::new(user, HistoryFloor::default())
    }

    fn seat(user: u64, channel: u64) -> VoiceState {
        VoiceState {
            user_id: UserId::new(user).unwrap(),
            channel_id: ChannelId::new(channel).unwrap(),
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            self_voice: disvoice_protocol::SelfVoice::Open,
        }
    }

    fn eviction(user: u64, channel: u64, reason: VoiceLeaveReason) -> Eviction {
        Eviction {
            user: UserId::new(user).unwrap(),
            channel: ChannelId::new(channel).unwrap(),
            reason,
        }
    }

    #[test]
    fn hidden_or_deleted_channels_free_their_seats() {
        let after = layout(vec![
            channel(1, ChannelAudience::Everyone),
            channel(2, ChannelAudience::Admins),
        ]);
        let guest = OnlineSession {
            guest: ChannelId::new(2).ok(),
            ..session(3, Role::Member)
        };
        let sessions = [session(1, Role::Member), session(2, Role::Admin), guest];
        let states = vec![
            seat(1, 1),
            seat(1, 2),
            seat(2, 2),
            seat(2, 3),
            seat(9, 2),
            seat(3, 2),
        ];
        let freed = unseen_seats(states, &after, &sessions);
        // F136: reserved channel → `restricted`, vanished channel → `deleted`.
        assert_eq!(
            freed,
            [
                eviction(1, 2, VoiceLeaveReason::Restricted),
                eviction(2, 3, VoiceLeaveReason::Deleted),
                eviction(9, 2, VoiceLeaveReason::Restricted),
            ]
        );
    }

    #[test]
    fn only_a_channel_made_public_is_a_gain() {
        let reserved = layout(vec![channel(1, ChannelAudience::Admins)]);
        let public = layout(vec![channel(1, ChannelAudience::Everyone)]);
        assert!(gains_access(Role::Member, &reserved, &public));
        assert!(!gains_access(Role::Admin, &reserved, &public));
        assert!(!gains_access(Role::Member, &public, &reserved));
        // A created channel arrives through `layout_changed`, without full state.
        let created = layout(vec![
            channel(1, ChannelAudience::Admins),
            channel(2, ChannelAudience::Everyone),
        ]);
        assert!(!gains_access(Role::Member, &reserved, &created));
    }
}
