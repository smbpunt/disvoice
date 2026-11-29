//! Modération (F41, F90, F108, tableau des rôles) : expulsion,
//! bannissement et débannissement par identité, promotion et
//! rétrogradation, micro coupé conservé par clé. Réservée aux admins.

mod store;

use disvoice_protocol::{
    BanDuration, DisconnectReason, ErrorCode, PublicKey, Role, ServerMute, UserId,
};

pub(crate) use store::{
    AdminKeys, BanList, BanRecord, BanWriter, KeyBan, MuteStore, UserDirectory,
};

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

/// Un admin ne s'expulse ni ne se bannit lui-même : il perdrait la main
/// sur le serveur sans le vouloir.
fn ensure_other(caller: UserId, target: UserId) -> Result<(), ErrorCode> {
    if caller == target {
        Err(ErrorCode::InvalidState)
    } else {
        Ok(())
    }
}

/// `kick` : la cible connectée reçoit `disconnected` (`kicked`) ; elle peut
/// revenir. Hors ligne : `not_found`.
pub(crate) async fn kick(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Moderate)?;
    ensure_other(caller.user_id, target)?;
    let reason = DisconnectReason::Kicked;
    match context.hub.disconnect(target, reason).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(ErrorCode::NotFound),
        Err(error) => Err(internal(error)),
    }
}

/// `ban` : bannit l'identité (F41), définitivement ou pour une durée ; si
/// elle est connectée, elle reçoit `disconnected` (`banned`). Le refus à la
/// reconnexion est fait par `auth::login`, d'après la clé.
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
    tracing::info!("utilisateur {target} banni par {}", caller.user_id);
    let reason = DisconnectReason::Banned {
        expiry: terms.expiry,
    };
    // Une cible hors ligne sera refusée à sa prochaine connexion.
    context
        .hub
        .disconnect(target, reason)
        .await
        .map(|_| ())
        .map_err(internal)
}

/// `unban` : lève le bannissement de cette identité (F90) ; elle peut
/// revenir aussitôt. Clé non bannie : `not_found`.
pub(crate) async fn unban(
    context: &Context,
    caller: Caller,
    key: PublicKey,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Moderate)?;
    context
        .database
        .call(move |db| store::unban(db, &key))
        .await
        .map_err(internal)??;
    tracing::info!(
        "bannissement de {} levé par {}",
        key.to_hex(),
        caller.user_id
    );
    Ok(())
}

/// `server_mute` (F108, F109) : coupe ou rétablit le micro d'un utilisateur,
/// connecté ou non ; la coupure est conservée par clé et appliquée par le
/// relais, qui jette sa voix. `server_mute_changed` est diffusé à tous. On
/// ne se coupe ni ne se rétablit soi-même (`forbidden`).
pub(crate) async fn server_mute(
    context: &Context,
    caller: Caller,
    target: UserId,
    state: ServerMute,
) -> Result<(), ErrorCode> {
    rights::authorize_voice_moderation(caller.role, caller.user_id, target)?;
    let now = context.clock.now();
    let revisions = context.mute_revisions.clone();
    // Numérotée dans le thread de la base, juste après l'écriture : le
    // relais applique les ordres dans l'ordre des écritures, et annonce
    // lui-même `server_mute_changed`.
    let revision = context
        .database
        .call(move |db| store::server_mute(db, target, state, now).map(|()| revisions.next()))
        .await
        .map_err(internal)??;
    tracing::info!("micro de {target} : {state:?} par {}", caller.user_id);
    context
        .voice
        .moderate(Moderation::Mute(target, state, revision))
        .await
}

/// `set_role` : la clé de la cible entre dans les admins ou en sort, puis
/// `role_changed` est diffusé. Rétrograder le dernier admin : `invalid_state`.
/// La cible reçoit `view_refreshed` ; rétrogradée, elle quitte d'abord un
/// vocal réservé (F75).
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
