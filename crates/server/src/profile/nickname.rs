//! `set_nickname` (F278, F283): one's own nickname, or another's for
//! whoever manages the members (F598).

use disvoice_protocol::{ErrorCode, Nickname, UserId};

use super::store::{self, ProfileError, Renamed};
use crate::hub::Rename;
use crate::members::TraceReader;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Gesture, Ownership};

/// Judges the right first, then the target and the uniqueness, in the job
/// that writes; a changed nickname goes to every session that knows the target
/// (`nickname_changed`, F602), and to the target renamed by another
/// (`profile_moderated`). The very same nickname changes nothing.
pub(super) async fn set(
    context: &Context,
    caller: Caller,
    target: UserId,
    nickname: Nickname,
) -> Result<(), ErrorCode> {
    let wanted = nickname.clone();
    let revisions = context.hub.profile_revisions();
    let (renamed, revision, traces) = context
        .run_against((caller.user_id, target), Gesture::Rename, move |db| {
            // Read first: once written, the change is always told.
            let traces = db.traces_of(target)?;
            let renamed = store::rename(db, target, &wanted)?;
            Ok::<_, ProfileError>((renamed, revisions.next(), traces))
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
                traces,
            };
            // First what plays: whoever arrives in between reads the new
            // nickname there, or is told of it by the hub.
            let entries = crate::playback::renamed(context, target).await;
            context.hub.rename(rename).await.map_err(internal)?;
            entries
        }
    }
}
