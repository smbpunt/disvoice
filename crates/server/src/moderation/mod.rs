//! Modération (F41, tableau des rôles) : expulsion, bannissement par
//! identité, promotion et rétrogradation. Réservée aux admins.

mod store;

use disvoice_protocol::{BanDuration, DisconnectReason, ErrorCode, Role, UserId};

pub(crate) use store::{BanRecord, BanWriter, RoleWriter, UserDirectory};

use crate::auth::login::{ConfigAdmin, effective_role};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use store::TargetError;

impl From<TargetError> for ErrorCode {
    fn from(error: TargetError) -> Self {
        match error {
            TargetError::NotFound => ErrorCode::NotFound,
            TargetError::Store(error) => internal(error),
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
/// reconnexion est fait par `auth::login`.
pub(crate) async fn ban(
    context: &Context,
    caller: Caller,
    target: UserId,
    duration: BanDuration,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Moderate)?;
    ensure_other(caller.user_id, target)?;
    let now = context.clock.now();
    let record = BanRecord {
        user_id: target,
        banned_by: caller.user_id,
        created_at: now,
        expiry: duration.expiry_from(now),
    };
    context
        .database
        .call(move |db| store::ban(db, &record))
        .await
        .map_err(internal)??;
    tracing::info!("utilisateur {target} banni par {}", caller.user_id);
    let reason = DisconnectReason::Banned {
        expiry: record.expiry,
    };
    // Une cible hors ligne sera refusée à sa prochaine connexion.
    context
        .hub
        .disconnect(target, reason)
        .await
        .map(|_| ())
        .map_err(internal)
}

/// `set_role` : enregistre le rôle et diffuse `role_changed`. Un admin du
/// fichier de configuration reste admin : c'est ce rôle effectif qui est
/// diffusé. La cible reçoit `view_refreshed` ; rétrogradée, elle quitte
/// d'abord un vocal réservé (F75).
pub(crate) async fn set_role(
    context: &Context,
    caller: Caller,
    target: UserId,
    role: Role,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageRoles)?;
    let key = context
        .database
        .call(move |db| store::set_role(db, target, role))
        .await
        .map_err(internal)??;
    let listed = if context.config.is_admin_key(&key) {
        ConfigAdmin::Listed
    } else {
        ConfigAdmin::NotListed
    };
    let effective = effective_role(role, listed);
    crate::view::change_role(context, target, effective).await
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
}
