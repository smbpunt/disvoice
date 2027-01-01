//! Profile pictures (F298 to F303): `set_avatar` makes a received upload
//! one's picture, `remove_avatar` removes one's own or, for whoever
//! manages the members, another's. A change goes to every session that knows
//! the member (`avatar_changed`, F602), whether they are connected, offline or
//! invisible: it is not a presence (S12). The previous picture leaves the disk with its last reference.

mod store;

use disvoice_protocol::{ErrorCode, UploadId, UserId};

use crate::files;
use crate::hub::{AvatarChange, AvatarUpdate};
use crate::members::TraceReader;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::Ownership;
use store::AvatarError;
pub(crate) use store::{Attached, AvatarReader, AvatarWriter, readable_avatar};

/// `set_avatar`: the upload of the session becomes its picture; a file
/// whose first bytes are neither PNG, JPEG nor WebP is refused
/// (`not_an_image`) and erased. The previous picture is erased from the
/// disk unless something else still holds its content.
pub(super) async fn set(context: &Context, caller: Caller, id: UploadId) -> Result<(), ErrorCode> {
    let (session, now) = (caller.session(), context.clock.now());
    let revisions = context.hub.profile_revisions();
    let user = caller.user_id;
    let (attached, revision, traces) = context
        .database
        .call(move |db| {
            // Read first: once written, the change is always told.
            let traces = db.traces_of(user)?;
            let attached = store::attach(db, (session, now), id)?;
            Ok::<_, AvatarError>((attached, revisions.next(), traces))
        })
        .await
        .map_err(internal)??;
    let update = match attached {
        Attached::NotAnImage => {
            files::collect(context).await;
            return Err(ErrorCode::NotAnImage);
        }
        Attached::Set(avatar) => AvatarUpdate::Set(avatar),
    };
    tracing::info!("user {} changed their picture", caller.user_id);
    let change = AvatarChange {
        user_id: user,
        update,
        revision,
        traces,
    };
    context.hub.change_avatar(change).await.map_err(internal)?;
    files::collect(context).await;
    Ok(())
}

/// `remove_avatar`: the right first, then the target and its picture
/// (`not_found` without one). A target whose picture another removed is
/// told if connected (`profile_moderated`).
pub(super) async fn remove(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let revisions = context.hub.profile_revisions();
    let met = context.met((user, target)).await?;
    let (revision, traces) = context
        .run(move |db| {
            let traces = db.traces_of(target)?;
            store::remove(db, user, (target, met))?;
            Ok::<_, AvatarError>((revisions.next(), traces))
        })
        .await?;
    tracing::info!(
        "picture of user {target} removed by user {}",
        caller.user_id
    );
    let change = AvatarChange {
        user_id: target,
        update: AvatarUpdate::Removed(Ownership::of(caller.user_id, target)),
        revision,
        traces,
    };
    context.hub.change_avatar(change).await.map_err(internal)?;
    files::collect(context).await;
    Ok(())
}
