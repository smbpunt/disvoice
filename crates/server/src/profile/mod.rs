//! Profile of a member (F277 to F283, F307, F314): nickname changed by the
//! member or by an admin, reading of a profile, number of members. The
//! rights are decided by `rights`; the storage traits are in `store`.

mod card;
mod nickname;
mod store;

use disvoice_protocol::{ErrorCode, ProfileRequest, RequestId};

pub(crate) use store::{MemberCounter, MemberStats, NicknameWriter};

use crate::net::Context;
use crate::net::dispatch::Caller;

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
        // Provisional (T102): statuses, taglines and links come with T106,
        // pictures with T108.
        ProfileRequest::SetStatus { .. }
        | ProfileRequest::SetTagline { .. }
        | ProfileRequest::SetLinks { .. }
        | ProfileRequest::ClearTagline { .. }
        | ProfileRequest::RemoveLink { .. }
        | ProfileRequest::SetAvatar { .. }
        | ProfileRequest::RemoveAvatar { .. } => Err(ErrorCode::InvalidState),
    }
}
