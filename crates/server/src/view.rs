//! What each session sees of the server, and its live tracking (F74, F75):
//! full state for `welcome` and `view_refreshed`, and who receives it after a
//! change of role or of channels. The decisions come from `rights`; this
//! module assembles and notifies. What a change takes away was already applied
//! when its write published the new rights (`storage::publication`).

use disvoice_protocol::{ChannelId, ErrorCode, OnlineUser, ServerMessage, ServerSnapshot, UserId};

use std::sync::Arc;

use crate::hub::{MembersNews, Repeated, StateSent};
use crate::net::{Context, internal};
use crate::playback::Deck;
use crate::profile::MemberCounter;
use crate::rights::{Channels, RightsRevision, Roles, Sight, can_see_channel};
use crate::roles::RolesReader;
use crate::server_info::{self, LayoutStore, ServerView, SettingsStore};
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
    let (viewer, roles, settings, channels, member_count, photo, theme) = context
        .run(move |store| {
            let read = (
                store.viewer_now(user, guest)?,
                store.roles_now()?,
                store.server_settings()?,
                store.channels_now()?,
                store.member_count()?,
                store.server_photo()?.map(|photo| photo.id),
                store.server_theme_id()?,
            );
            Ok::<_, StoreError>(read)
        })
        .await?;
    let voice = context.voice.snapshot().await.map_err(internal)?;
    let unread = crate::chat::unread_for(context, user).await?;
    let conversation_unread = crate::direct::unread_for(context, user).await?;
    let direct_peers = crate::direct::peers_for(context, user).await?;
    // Read last: the clocks they carry run from this instant.
    let playbacks = context.playback.playing().await.map_err(internal)?;
    let mut seats = voice.states.iter();
    let seat = seats.find(|state| state.user_id == user);
    let view = ServerView {
        settings,
        program: context.music.presence(),
        channels,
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
/// Offline, nothing is sent but all is gathered the same: the admin who changes the role of an invisible member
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
    crate::members::changed(context, MembersNews::Roles(user)).await?;
    refreshed
}

/// Who may do what where, read by the job that changes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Access {
    /// Roles, and those of each identity.
    pub(crate) roles: Arc<Roles>,
    /// Channels and what applies to them.
    pub(crate) channels: Arc<Channels>,
}

impl Access {
    /// That of this very moment.
    pub(crate) fn now<S: RolesReader + LayoutStore>(store: &S) -> Result<Self, StoreError> {
        Ok(Self {
            roles: store.roles_now()?,
            channels: store.channels_now()?,
        })
    }

    /// Who sees what, to compare it with another.
    pub(crate) fn sight(&self) -> Sight<'_> {
        Sight {
            roles: &self.roles,
            channels: &self.channels,
        }
    }
}

/// The rights before and after a written change, which already published the
/// new ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Change {
    /// What they were.
    pub(crate) before: Access,
    /// What they are.
    pub(crate) after: Access,
}

impl Change {
    /// Must this member receive a full state? If their rights on the server are
    /// not what they were, or if they now see a channel that already existed but
    /// was hidden from them: its messages and unread counts are new to them. A
    /// created channel arrives through `layout_changed`.
    pub(crate) fn calls_for_state(&self, user: UserId) -> bool {
        let (before, after) = (&self.before, &self.after);
        let powers = before
            .roles
            .powers_of(user)
            .zip(after.roles.powers_of(user));
        let Some((old, now)) = powers else {
            return false;
        };
        let mut gained = after.channels.iter().filter(|(channel, rules)| {
            let known = before.channels.policy(channel.id);
            known.is_some_and(|known| !can_see_channel(old, &known))
                && can_see_channel(now, &rules.policy)
        });
        !now.allows_like(old) || gained.next().is_some()
    }

    fn deletes_channels(&self) -> bool {
        let mut before = self.before.channels.iter();
        before.any(|(channel, _)| self.after.channels.rules(channel.id).is_none())
    }

    /// Does some channel keep its files or its messages for another time?
    fn changes_retention(&self) -> bool {
        self.after.channels.iter().any(|(channel, now)| {
            let before = self.before.channels.rules(channel.id);
            before.is_some_and(|before| {
                (before.keep_files, before.keep_messages) != (now.keep_files, now.keep_messages)
            })
        })
    }
}

/// What follows a change of the roles themselves, as [`follow`] says, and those
/// who list the members receive `members_changed`.
pub(crate) async fn follow_roles(
    context: &Context,
    change: Change,
    moved: &[UserId],
) -> Result<(), ErrorCode> {
    let followed = follow(context, &change, moved).await;
    crate::members::changed(context, MembersNews::Any).await?;
    followed
}

/// What follows a change of the channels or of their settings, as [`follow`]
/// says; one without effect is told again all the same.
pub(crate) async fn follow_layout(
    context: &Context,
    change: Change,
    moved: &[UserId],
) -> Result<(), ErrorCode> {
    let (before, after) = (&change.before.channels, &change.after.channels);
    if Effect::of(before.layout(), after.layout()) == Effect::Unchanged {
        let told = context.hub.repeat(Repeated::Layout).await;
        return told.map_err(internal);
    }
    follow(context, &change, moved).await
}

/// The registry already told `layout_changed` to each, and seats and videos are
/// freed. The contents of the deleted channels are erased, a new retention is
/// applied, whatever moved it: a setting, a category, a role never does. Then
/// those who need a full state receive `view_refreshed`, but `moved`, whose
/// roles changed too: they receive it with their roles.
async fn follow(context: &Context, change: &Change, moved: &[UserId]) -> Result<(), ErrorCode> {
    if change.deletes_channels() {
        crate::files::collect(context).await;
    }
    if change.changes_retention() {
        context.retention.request();
    }
    for session in context.hub.sessions().await.map_err(internal)? {
        let user = session.user.user_id;
        if !moved.contains(&user) && change.calls_for_state(user) {
            refresh(context, user).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
