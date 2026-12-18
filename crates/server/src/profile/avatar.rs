//! Profile pictures (F298 to F303): `set_avatar` makes a received upload
//! one's picture, `remove_avatar` removes one's own or, for an admin,
//! anyone's. A change goes to every session (`avatar_changed`), whether the
//! member is connected, offline or invisible: it is not a presence (S12).
//! The previous picture leaves the disk with its last reference.

mod store;

use disvoice_protocol::{ErrorCode, UploadId, UserId};

pub(crate) use store::{AvatarReader, AvatarWriter, readable_avatar};

use self::store::Attached;
use crate::files;
use crate::hub::{AvatarChange, AvatarUpdate};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::Ownership;

/// `set_avatar`: the upload of the session becomes its picture; a file
/// whose first bytes are neither PNG, JPEG nor WebP is refused
/// (`not_an_image`) and erased. The previous picture is erased from the
/// disk unless something else still holds its content.
pub(super) async fn set(context: &Context, caller: Caller, id: UploadId) -> Result<(), ErrorCode> {
    let (session, now) = (caller.session(), context.clock.now());
    let revisions = context.hub.profile_revisions();
    let (attached, revision) = context
        .database
        .call(move |db| (store::attach(db, (session, now), id), revisions.next()))
        .await
        .map_err(internal)?;
    let update = match attached? {
        Attached::NotAnImage => {
            files::collect(context).await;
            return Err(ErrorCode::NotAnImage);
        }
        Attached::Set(avatar) => AvatarUpdate::Set(avatar),
    };
    tracing::info!("user {} changed their picture", caller.user_id);
    let change = AvatarChange {
        user_id: caller.user_id,
        update,
        revision,
    };
    context.hub.change_avatar(change).await.map_err(internal)?;
    files::collect(context).await;
    Ok(())
}

/// `remove_avatar`: the right first, then the target and its picture
/// (`not_found` without one). A target whose picture an admin removed is
/// told if connected (`profile_moderated`), never the admin themselves.
pub(super) async fn remove(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let by = (caller.user_id, caller.role);
    let revisions = context.hub.profile_revisions();
    let (removed, revision) = context
        .database
        .call(move |db| (store::remove(db, by, target), revisions.next()))
        .await
        .map_err(internal)?;
    removed?;
    tracing::info!(
        "picture of user {target} removed by user {}",
        caller.user_id
    );
    let change = AvatarChange {
        user_id: target,
        update: AvatarUpdate::Removed(Ownership::of(caller.user_id, target)),
        revision,
    };
    context.hub.change_avatar(change).await.map_err(internal)?;
    files::collect(context).await;
    Ok(())
}
