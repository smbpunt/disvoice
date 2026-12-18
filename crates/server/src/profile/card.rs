//! `fetch_profile` (F277, F307): the profile of a known member, connected
//! or not, to the requester alone.

use disvoice_protocol::{
    ErrorCode, Profile, ProfileEvent, ProfileLinks, RequestId, ServerMessage, Status, UserId,
};

use super::store;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};

/// Reads the profile of `target` and sends it in `profile`; an unknown
/// user is `not_found`. A banned member keeps their profile.
pub(super) async fn fetch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    target: UserId,
) -> Result<(), ErrorCode> {
    let stored = context
        .database
        .call(move |db| store::read_profile(db, target))
        .await
        .map_err(internal)??;
    let online = context
        .hub
        .session_of(target)
        .await
        .map_err(internal)?
        .is_some();
    let profile = Profile {
        user_id: target,
        nickname: stored.nickname,
        role: stored.role,
        // Provisional (T102): the status shown, and who sees an invisible
        // member, come with T106.
        status: online.then_some(Status::Online),
        // Provisional (T102): taglines and links come with T106, pictures
        // with T108.
        tagline: None,
        links: ProfileLinks::default(),
        avatar: None,
        member_since: stored.member_since,
        message_count: stored.message_count,
    };
    let answer = ServerMessage::Profile(ProfileEvent::Profile {
        request_id,
        profile,
    });
    let sent = context.hub.send_to(caller.user_id, answer).await;
    sent.map_err(internal)
}
