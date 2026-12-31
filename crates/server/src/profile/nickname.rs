//! `set_nickname` (F278, F283): one's own nickname, or another's for an
//! admin.

use disvoice_protocol::{ErrorCode, Nickname, UserId};

use super::store::{self, Renamed};
use crate::hub::Rename;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Ownership, authorize_profile_change};

/// Judges the right first, then the target and the uniqueness, in the job
/// that writes; a changed nickname goes to every session
/// (`nickname_changed`), and to the target renamed by an admin
/// (`profile_moderated`). The very same nickname changes nothing.
pub(super) async fn set(
    context: &Context,
    caller: Caller,
    target: UserId,
    nickname: Nickname,
) -> Result<(), ErrorCode> {
    let wanted = nickname.clone();
    let revisions = context.hub.profile_revisions();
    let by = caller.user_id;
    let judge = move |role| authorize_profile_change(role, by, target);
    let (renamed, revision) = context
        .run_if(by, judge, move |db| {
            store::rename(db, target, &wanted).map(|renamed| (renamed, revisions.next()))
        })
        .await?;
    match renamed {
        Renamed::Same => Ok(()),
        Renamed::Changed => {
            tracing::info!(
                "user {target} renamed {nickname} by user {}",
                caller.user_id
            );
            let rename = Rename {
                user_id: target,
                nickname,
                by: Ownership::of(caller.user_id, target),
                revision,
            };
            // First what plays: whoever arrives in between reads the new
            // nickname there, or is told of it by the hub.
            let entries = crate::playback::renamed(context, target).await;
            context.hub.rename(rename).await.map_err(internal)?;
            entries
        }
    }
}
