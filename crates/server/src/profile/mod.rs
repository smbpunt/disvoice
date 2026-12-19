//! Profile of a member (F277 to F303, F307, F312, F314): nickname changed
//! by the member or by an admin, status of the session, tagline and links,
//! picture, reading of a profile, number of members. The rights are decided by
//! `rights`, who sees whom by the registry; the storage traits are in
//! `store` and `parts`.

mod avatar;
mod card;
mod edit;
mod nickname;
mod parts;
mod store;

use disvoice_protocol::{ErrorCode, ProfileRequest, RequestId};

pub(crate) use avatar::{Attached, AvatarReader, AvatarWriter, readable_avatar};
pub(crate) use parts::{ProfileFeaturesWriter, ProfilePartsReader, ProfilePartsWriter};
pub(crate) use store::{MemberCounter, MemberStats, NicknameWriter};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};

/// Handles a request of protocol 8. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: ProfileRequest,
) -> Result<(), ErrorCode> {
    match request {
        ProfileRequest::SetNickname { user_id, nickname } => {
            nickname::set(context, caller, user_id, nickname).await
        }
        ProfileRequest::FetchProfile { user_id } => {
            card::fetch(context, caller, request_id, user_id).await
        }
        ProfileRequest::SetStatus { status } => {
            // The status lives in the session only (F287); the server never
            // decides one, it only takes the one chosen by the client.
            let set = context
                .hub
                .set_status(caller.user_id, caller.serial, status);
            set.await.map_err(internal)?;
            // Back to a visible status: the readings kept back go out
            // (F328, F286 extended).
            crate::direct::publish_kept_reads(context, caller.user_id).await;
            Ok(())
        }
        ProfileRequest::SetTagline { tagline } => edit::set_tagline(context, caller, tagline).await,
        ProfileRequest::SetLinks { links } => edit::set_links(context, caller, links).await,
        ProfileRequest::ClearTagline { user_id } => {
            edit::clear_tagline(context, caller, user_id).await
        }
        ProfileRequest::RemoveLink { user_id, link } => {
            edit::remove_link(context, caller, user_id, link).await
        }
        ProfileRequest::SetAvatar { upload_id } => avatar::set(context, caller, upload_id).await,
        ProfileRequest::RemoveAvatar { user_id } => avatar::remove(context, caller, user_id).await,
    }
}
