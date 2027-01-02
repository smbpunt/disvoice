//! Moderation (F41, F90, F108, F598): kick, ban and unban by identity, mic
//! mute kept by key.

mod store;

use disvoice_protocol::{
    BanDuration, DisconnectReason, ErrorCode, PublicKey, ServerMute, UserId, VoiceLeaveReason,
};

pub(crate) use store::{
    AdminKeys, BanList, BanRecord, BanWriter, KeyBan, MuteStore, UserDirectory, removes_last_admin,
};

use crate::auth::login::UserLookup;
use crate::hub::MembersNews;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::Gesture;
use crate::rights::members::authorize_bans;
use crate::storage::StoreError;
use crate::voice::Moderation;
use store::{BanTerms, ModerationError};

impl From<ModerationError> for ErrorCode {
    fn from(error: ModerationError) -> Self {
        match error {
            ModerationError::NotFound => ErrorCode::NotFound,
            ModerationError::Store(error) => internal(error),
        }
    }
}

/// `kick`: the connected target receives `disconnected` (`kicked`); they can
/// come back. Offline, or invisible outside voice and thus seen as offline
/// by the caller: `not_found`, and nothing happens (F286, S5).
pub(crate) async fn kick(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    // The rank before the presence: an invisible admin answers like the others.
    let people = (caller.user_id, target);
    // Met before they leave the voice, where some only see them.
    let met = context.met(people).await?;
    context
        .run_against(people, Gesture::Kick, |_| Ok::<_, StoreError>(()))
        .await?;
    let seen = context.hub.status_seen(target, caller.user_id).await;
    if seen.map_err(internal)?.is_none() {
        return Err(ErrorCode::NotFound);
    }
    // Judged again by those who act: nothing is written that would hold the
    // right and the act together. The voice first (F136).
    let by = caller.user_id;
    let order = Moderation::Kick { by, user: target };
    if let Err(code) = context.voice.moderate(order).await {
        tracing::warn!(?target, ?code, "kick without leaving the voice");
    }
    if context
        .hub
        .kick(by, (target, met))
        .await
        .map_err(internal)??
    {
        Ok(())
    } else {
        Err(ErrorCode::NotFound)
    }
}

/// Reason for leaving voice of a user disconnected by the server.
fn leave_reason(reason: DisconnectReason) -> VoiceLeaveReason {
    match reason {
        DisconnectReason::Kicked => VoiceLeaveReason::Kicked,
        DisconnectReason::Banned { .. } => VoiceLeaveReason::Banned,
        DisconnectReason::SessionReplaced
        | DisconnectReason::ServerShutdown
        | DisconnectReason::Unknown => VoiceLeaveReason::Disconnected,
    }
}

/// Disconnects `target` for this reason; `false` if they are offline.
/// They first leave voice, with the matching reason (`kicked`,
/// `banned`): `voice_left` goes before `user_disconnected` (F136). If the
/// voice task no longer answers, the disconnection takes place anyway.
pub(crate) async fn expel(
    context: &Context,
    target: UserId,
    reason: DisconnectReason,
) -> Result<bool, ErrorCode> {
    if let Err(code) = context.voice.leave(target, leave_reason(reason)).await {
        tracing::warn!(
            ?target,
            ?code,
            "voice departure impossible, disconnecting anyway"
        );
    }
    context
        .hub
        .disconnect(target, reason)
        .await
        .map_err(internal)
}

/// `ban`: bans the identity (F41), permanently or for a duration; if
/// they are connected, they receive `disconnected` (`banned`). The refusal at
/// reconnection is done by `auth::login`, from the key. Then their
/// conversations learn it (F332), and those who list the members
/// (`members_changed`).
pub(crate) async fn ban(
    context: &Context,
    caller: Caller,
    target: UserId,
    duration: BanDuration,
) -> Result<(), ErrorCode> {
    let now = context.clock.now();
    let terms = BanTerms {
        banned_by: caller.user_id,
        created_at: now,
        expiry: duration.expiry_from(now),
    };
    context
        .run_against((caller.user_id, target), Gesture::Ban, move |db| {
            store::ban(db, target, terms)
        })
        .await?;
    tracing::info!("user {target} banned by {}", caller.user_id);
    let reason = DisconnectReason::Banned {
        expiry: terms.expiry,
    };
    // An offline target will be refused at their next connection.
    expel(context, target, reason).await?;
    crate::direct::banned(context, target).await;
    crate::members::changed(context, MembersNews::Ban(Some(target))).await
}

/// `unban`: lifts the ban of this identity (F90); they can
/// come back right away, and their conversations open again (F332); those who list the
/// members receive `members_changed`. Key not banned: `not_found`.
pub(crate) async fn unban(
    context: &Context,
    caller: Caller,
    key: PublicKey,
) -> Result<(), ErrorCode> {
    let user = context
        .run_if(caller.user_id, authorize_bans, move |db| {
            store::unban(db, &key)?;
            Ok::<_, ModerationError>(db.user_by_key(&key)?.map(|record| record.id))
        })
        .await?;
    tracing::info!("ban of {} lifted by {}", key.to_hex(), caller.user_id);
    if let Some(user) = user {
        crate::direct::unbanned(context, user).await;
    }
    crate::members::changed(context, MembersNews::Ban(user)).await
}

/// `server_mute` (F108, F109): mutes or unmutes the mic of a user,
/// connected or not; the mute is kept by key and applied by the
/// relay, which drops their voice. `server_mute_changed` is broadcast to everyone. One
/// neither mutes nor unmutes oneself (`forbidden`). Whoever is not an admin
/// only mutes someone in a voice channel that they see (F600).
pub(crate) async fn server_mute(
    context: &Context,
    caller: Caller,
    target: UserId,
    state: ServerMute,
) -> Result<(), ErrorCode> {
    let by = caller.user_id;
    let asked = Moderation::CanMute { by, user: target };
    context.voice.moderate(asked).await?;
    let now = context.clock.now();
    let revisions = context.mute_revisions.clone();
    // Numbered in the database thread, right after the write: the
    // relay applies the orders in the order of the writes, and announces
    // `server_mute_changed` itself.
    let revision = context
        .run_against((by, target), Gesture::Mute, move |db| {
            store::server_mute(db, target, state, now).map(|()| revisions.next())
        })
        .await?;
    tracing::info!("mic of {target}: {state:?} by {}", caller.user_id);
    context
        .voice
        .moderate(Moderation::Mute(target, state, revision))
        .await
}
