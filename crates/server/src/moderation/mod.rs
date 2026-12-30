//! Moderation (F41, F90, F108, role table): kick,
//! ban and unban by identity, promotion and
//! demotion, mic mute kept by key. Reserved to admins.

mod store;

use disvoice_protocol::{
    BanDuration, DisconnectReason, ErrorCode, PublicKey, Role, ServerMute, UserId, VoiceLeaveReason,
};

pub(crate) use store::{
    AdminKeys, BanList, BanRecord, BanWriter, KeyBan, MuteStore, UserDirectory,
};

use crate::auth::login::UserLookup;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{self, Action, authorize};
use crate::voice::Moderation;
use store::{BanTerms, ModerationError};

impl From<ModerationError> for ErrorCode {
    fn from(error: ModerationError) -> Self {
        match error {
            ModerationError::NotFound => ErrorCode::NotFound,
            ModerationError::LastAdmin => ErrorCode::InvalidState,
            ModerationError::Store(error) => internal(error),
        }
    }
}

/// An admin neither kicks nor bans themselves: they would lose control
/// of the server without meaning to.
fn ensure_other(caller: UserId, target: UserId) -> Result<(), ErrorCode> {
    if caller == target {
        Err(ErrorCode::InvalidState)
    } else {
        Ok(())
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
    authorize(caller.role, Action::Moderate)?;
    ensure_other(caller.user_id, target)?;
    let seen = context.hub.status_seen(target, caller.user_id).await;
    if seen.map_err(internal)?.is_none() {
        return Err(ErrorCode::NotFound);
    }
    if expel(context, target, DisconnectReason::Kicked).await? {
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
        DisconnectReason::SessionReplaced | DisconnectReason::ServerShutdown => {
            VoiceLeaveReason::Disconnected
        }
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
/// conversations learn it (F332), and the admins (`members_changed`).
pub(crate) async fn ban(
    context: &Context,
    caller: Caller,
    target: UserId,
    duration: BanDuration,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Moderate)?;
    ensure_other(caller.user_id, target)?;
    let now = context.clock.now();
    let terms = BanTerms {
        banned_by: caller.user_id,
        created_at: now,
        expiry: duration.expiry_from(now),
    };
    context
        .database
        .call(move |db| store::ban(db, target, terms))
        .await
        .map_err(internal)??;
    tracing::info!("user {target} banned by {}", caller.user_id);
    let reason = DisconnectReason::Banned {
        expiry: terms.expiry,
    };
    // An offline target will be refused at their next connection.
    expel(context, target, reason).await?;
    crate::direct::banned(context, target).await;
    crate::members::changed(context).await
}

/// `unban`: lifts the ban of this identity (F90); they can
/// come back right away, and their conversations open again (F332); the admins
/// receive `members_changed`. Key not banned: `not_found`.
pub(crate) async fn unban(
    context: &Context,
    caller: Caller,
    key: PublicKey,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Moderate)?;
    let user = context
        .database
        .call(move |db| {
            store::unban(db, &key)?;
            Ok::<_, ModerationError>(db.user_by_key(&key)?.map(|record| record.id))
        })
        .await
        .map_err(internal)??;
    tracing::info!("ban of {} lifted by {}", key.to_hex(), caller.user_id);
    if let Some(user) = user {
        crate::direct::unbanned(context, user).await;
    }
    crate::members::changed(context).await
}

/// `server_mute` (F108, F109): mutes or unmutes the mic of a user,
/// connected or not; the mute is kept by key and applied by the
/// relay, which drops their voice. `server_mute_changed` is broadcast to everyone. One
/// neither mutes nor unmutes oneself (`forbidden`).
pub(crate) async fn server_mute(
    context: &Context,
    caller: Caller,
    target: UserId,
    state: ServerMute,
) -> Result<(), ErrorCode> {
    rights::authorize_voice_moderation(caller.role, caller.user_id, target)?;
    let now = context.clock.now();
    let revisions = context.mute_revisions.clone();
    // Numbered in the database thread, right after the write: the
    // relay applies the orders in the order of the writes, and announces
    // `server_mute_changed` itself.
    let revision = context
        .database
        .call(move |db| store::server_mute(db, target, state, now).map(|()| revisions.next()))
        .await
        .map_err(internal)??;
    tracing::info!("mic of {target}: {state:?} by {}", caller.user_id);
    context
        .voice
        .moderate(Moderation::Mute(target, state, revision))
        .await
}

/// `set_role`: the key of the target enters or leaves the admins, then
/// `role_changed` is broadcast. Demoting the last admin: `invalid_state`.
/// The target receives `view_refreshed`; demoted, they first leave a
/// reserved voice channel (F75).
pub(crate) async fn set_role(
    context: &Context,
    caller: Caller,
    target: UserId,
    role: Role,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageRoles)?;
    let now = context.clock.now();
    context
        .database
        .call(move |db| store::set_role(db, target, role, now))
        .await
        .map_err(internal)??;
    crate::view::change_role(context, target, role).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admins_cannot_target_themselves() {
        let (me, other) = (UserId::new(1).unwrap(), UserId::new(2).unwrap());
        assert_eq!(ensure_other(me, me), Err(ErrorCode::InvalidState));
        assert_eq!(ensure_other(me, other), Ok(()));
    }

    #[test]
    fn last_admin_is_an_invalid_state() {
        assert_eq!(
            ErrorCode::from(ModerationError::LastAdmin),
            ErrorCode::InvalidState
        );
        assert_eq!(
            ErrorCode::from(ModerationError::NotFound),
            ErrorCode::NotFound
        );
    }
}
