//! What each session sees of the server, and its live tracking (F74, F75):
//! full state for `welcome` and `view_refreshed`, leaving voice in a
//! channel that became invisible, stopping the shares that are no longer allowed
//! (F119), role change. The decisions come from `rights`; this
//! module assembles and notifies.

use disvoice_protocol::{
    ChannelId, ChannelInfo, ErrorCode, OnlineUser, Role, ServerMessage, ServerSnapshot, ShareInfo,
    ShareStopReason, UserId, VoiceLeaveReason, VoiceState,
};

use crate::hub::{LayoutRevision, OnlineSession};
use crate::layout::Applied;
use crate::net::{Context, internal};
use crate::profile::MemberCounter;
use crate::rights::{self, Action, Viewer};
use crate::server_info::{self, Layout, LayoutStore, ServerView, SettingsStore, share_policy};
use crate::server_photo::ServerPhotoReader;
use crate::storage::StoreError;
use crate::voice::requests::read_layout;
use crate::voice::{Eviction, ShareOrder, priority_requests};

/// Server state as seen by `user`, for `welcome` and `view_refreshed`.
pub(crate) async fn snapshot_for(
    context: &Context,
    user: UserId,
    viewer: Viewer,
    users: Vec<OnlineUser>,
) -> Result<ServerSnapshot, ErrorCode> {
    let (settings, layout, member_count, photo) = context
        .database
        .call(|store| {
            let read = (
                store.server_settings()?,
                store.layout()?,
                store.member_count()?,
                store.server_photo()?.map(|photo| photo.id),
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
    let view = ServerView {
        settings,
        layout,
        photo,
        users,
        voice_states: voice.states,
        shares: voice.shares,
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
/// sent in the turn of the attenuation, for an older one not to follow the
/// announcement of a newer one (F438).
pub(crate) async fn refresh(context: &Context, user: UserId) -> Result<(), ErrorCode> {
    let gather = async {
        let Some(session) = context.hub.session_of(user).await.map_err(internal)? else {
            return Ok(None);
        };
        let users = context.hub.users_for(user).await.map_err(internal)?;
        let server = snapshot_for(context, user, session.viewer(), users).await?;
        Ok(Some(ServerMessage::ViewRefreshed { server }))
    };
    let send = async |message| match message {
        Some(message) => context.hub.send_to(user, message).await.map_err(internal),
        None => Ok(()),
    };
    context.attenuation.in_turn(gather, send).await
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
/// a demoted admin leaves a reserved voice channel, then the target receives
/// `view_refreshed` (F75).
pub(crate) async fn change_role(
    context: &Context,
    user: UserId,
    role: Role,
) -> Result<(), ErrorCode> {
    context.hub.set_role(user, role).await.map_err(internal)?;
    priority_requests::role_changed(context, user, role).await?;
    let layout = context
        .database
        .call(|store| store.layout())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    evict_unseen(context, &layout).await?;
    stop_shares_against(context, &layout).await?;
    refresh(context, user).await
}

/// Stops the shares that the right of their channel no longer allows their
/// sharer (F119), after a change of right, of role or a share
/// announced during that change.
pub(crate) async fn stop_unallowed_shares(context: &Context) -> Result<(), ErrorCode> {
    let layout = read_layout(context).await?;
    stop_shares_against(context, &layout).await
}

async fn stop_shares_against(context: &Context, layout: &Layout) -> Result<(), ErrorCode> {
    let sessions = context.hub.sessions().await.map_err(internal)?;
    let shares = context.voice.snapshot().await.map_err(internal)?.shares;
    let unallowed = unallowed_shares(&shares, layout, &sessions);
    if unallowed.is_empty() {
        return Ok(());
    }
    let order = ShareOrder::Stop(unallowed, ShareStopReason::NotAllowed);
    context.voice.share(order).await
}

/// Sharers that the sharing right of their channel no longer authorizes. A
/// sharer unknown to the registry is treated as a member; a vanished
/// channel is left to the voice exit (`left_voice`).
fn unallowed_shares(
    shares: &[ShareInfo],
    layout: &Layout,
    sessions: &[OnlineSession],
) -> Vec<UserId> {
    shares
        .iter()
        .filter(|share| {
            let Some(channel) = layout.channels.iter().find(|c| c.id == share.channel_id) else {
                return false;
            };
            let role = sessions
                .iter()
                .find(|session| session.user.user_id == share.user_id)
                .map_or(Role::Member, |session| session.user.role);
            !rights::is_allowed(role, Action::Share(share_policy(channel.kind)))
        })
        .map(|share| share.user_id)
        .collect()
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

/// Frees the seats and stops the shares that the new layout forbids.
async fn clear_unseen(context: &Context, after: &Layout) -> Result<(), ErrorCode> {
    evict_unseen(context, after).await?;
    stop_shares_against(context, after).await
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
        Position, SharePolicy,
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

    fn session(id: u64, role: Role) -> OnlineSession {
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

    /// F119: a change of right stops the shares that are no longer
    /// allowed to their sharer.
    #[test]
    fn shares_no_longer_allowed_are_listed() {
        let voice = |id, share| ChannelInfo {
            kind: ChannelKind::Voice {
                bitrate: disvoice_protocol::Bitrate::DEFAULT,
                share,
            },
            ..channel(id, ChannelAudience::Everyone)
        };
        let after = layout(vec![
            voice(1, SharePolicy::Admins),
            voice(2, SharePolicy::Nobody),
            voice(3, SharePolicy::Everyone),
        ]);
        let share = |user, channel| ShareInfo {
            user_id: UserId::new(user).unwrap(),
            channel_id: ChannelId::new(channel).unwrap(),
            source: disvoice_protocol::ShareSource::Screen,
            audio: disvoice_protocol::ShareAudio::Silent,
        };
        let sessions = [session(1, Role::Member), session(2, Role::Admin)];
        let shares = [
            share(1, 1),
            share(2, 1),
            share(2, 2),
            share(1, 3),
            share(1, 9),
        ];
        let stopped: Vec<u64> = unallowed_shares(&shares, &after, &sessions)
            .into_iter()
            .map(UserId::get)
            .collect();
        assert_eq!(stopped, [1, 2]);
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
