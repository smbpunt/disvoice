//! Picture of the server (F361 to F366): an admin makes a received upload of
//! target `server_photo` the picture (`set_server_photo`) or removes it
//! (`remove_server_photo`); every session hears of it
//! (`server_photo_changed`). It travels like a profile picture: same
//! transport, same quota code (total quota only), same route
//! `GET /avatars/<id>`, its type checked by its first bytes. The previous
//! picture leaves the disk with its last reference. `server_photo` of the
//! file disables it without erasing it.

mod store;

use disvoice_protocol::{AvatarId, DirectEvent, ErrorCode, ServerMessage, UploadId};

pub(crate) use store::{
    ServerPhotoReader, ServerPhotoSwitch, ServerPhotoWriter, StoredPhoto, readable_server_photo,
    shown,
};

use crate::files;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::profile::Attached;

/// `set_server_photo`: the upload of the session becomes the picture of
/// the server; a file whose first bytes are neither PNG, JPEG nor WebP is
/// refused (`not_an_image`) and erased. The previous picture is erased from
/// the disk unless something else still holds its content.
pub(crate) async fn set(context: &Context, caller: Caller, id: UploadId) -> Result<(), ErrorCode> {
    let (session, now) = (caller.session(), context.clock.now());
    let outcome = context
        .run(move |db| {
            let powers = db.powers_now(session.user)?;
            store::attach(db, (session, powers, now), id)
        })
        .await?;
    files::collect(context).await;
    match outcome {
        Attached::NotAnImage => Err(ErrorCode::NotAnImage),
        Attached::Set(_) => {
            tracing::info!("user {} changed the picture of the server", caller.user_id);
            publish_shown(context).await
        }
    }
}

/// `remove_server_photo`: the server goes back to its initials (F362).
pub(crate) async fn remove(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    context
        .run(move |db| {
            let powers = db.powers_now(user)?;
            store::remove(db, powers)
        })
        .await?;
    tracing::info!("user {} removed the picture of the server", caller.user_id);
    files::collect(context).await;
    announce(context, None).await
}

/// `server_photo_changed` with the picture shown now, read again from the
/// database, to every session: a new picture, or a state changed in the
/// configuration (F366), which may have hidden it in between.
pub(crate) async fn publish_shown(context: &Context) -> Result<(), ErrorCode> {
    let photo = context
        .database
        .call(|db| shown(db))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    announce(context, photo).await
}

/// `server_photo_changed` to every session.
async fn announce(context: &Context, photo: Option<AvatarId>) -> Result<(), ErrorCode> {
    let message = ServerMessage::Direct(DirectEvent::ServerPhotoChanged { photo });
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}
