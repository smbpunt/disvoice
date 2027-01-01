//! `fetch_profile` (F277, F307): the profile of a known member, connected
//! or not, to the requester alone.

use disvoice_protocol::{ErrorCode, Profile, ProfileEvent, RequestId, ServerMessage, UserId};

use super::{AvatarReader, parts, store};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Met, Powers, acquaintance, parts_for};
use crate::roles::RolesReader;

/// Reads the profile of `target` and sends it in `profile`; an unknown
/// user is `not_found`, and so is, before anything is read of them, whoever the
/// caller does not know enough (F602). A banned member keeps their profile. The status is
/// the one the registry shows the caller: `null` for an offline member, and
/// for an invisible one outside voice, whoever asks but themselves (F286).
/// A disabled part reads empty, except for whoever manages the members (F312); the picture is
/// always given (F303). `direct` says what the caller can do from it,
/// never a block (F378).
pub(super) async fn fetch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    target: UserId,
) -> Result<(), ErrorCode> {
    let reader = caller.user_id;
    let now = context.clock.now();
    let (powers, stored, details, avatar, direct) = context
        .run(move |db| {
            let powers = db.powers_now(reader)?;
            let rank = db.roles_now()?.powers_of(target).unwrap_or(Powers::NONE);
            if !acquaintance((reader, powers), (target, rank), Met::NOWHERE).is_known() {
                return Err(store::ProfileError::NotFound);
            }
            let stored = store::read_profile(db, target)?;
            let details = parts::read_parts(db, target)?;
            let avatar = db.avatar_of(target)?;
            let direct = crate::direct::availability(db, (reader, powers), target, now)?;
            Ok::<_, store::ProfileError>((powers, stored, details, avatar, direct))
        })
        .await?;
    let status = context.hub.status_seen(target, caller.user_id).await;
    let (tagline, links) = parts_for(powers, details.features, details.tagline, details.links);
    let profile = Profile {
        user_id: target,
        nickname: stored.nickname,
        standing: stored.standing,
        status: status.map_err(internal)?,
        tagline,
        links,
        // Given even while pictures are disabled: the client ignores it then.
        avatar,
        member_since: stored.member_since,
        message_count: stored.message_count,
        direct,
    };
    let answer = ServerMessage::Profile(ProfileEvent::Profile {
        request_id,
        profile,
    });
    let sent = context.hub.send_to(caller.user_id, answer).await;
    sent.map_err(internal)
}
