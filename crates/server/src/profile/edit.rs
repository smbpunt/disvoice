//! Tagline and links (F293 to F296): a member changes their own, whoever
//! manages the members removes those of another. A change goes to every session
//! that may read the profile (`profile_changed`, F602), whether the member is connected, offline or
//! invisible: it is not a presence (S12).

use disvoice_protocol::{
    ErrorCode, ProfileEvent, ProfileLink, ProfileLinks, ProfileModeration, ServerMessage, Tagline,
    UserId,
};

use super::parts::{self, Outcome};
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Gesture, Ownership};

/// `set_tagline`: one's own tagline, or none; refused when taglines are
/// disabled (`profile_part_disabled`, F312).
pub(super) async fn set_tagline(
    context: &Context,
    caller: Caller,
    tagline: Option<Tagline>,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let outcome = context
        .database
        .call(move |db| parts::change_tagline(db, user, tagline))
        .await
        .map_err(internal)??;
    announce(context, user, outcome).await
}

/// `set_links`: one's own links, the whole list in its order (the protocol
/// already refused more than 5 or a duplicate); refused when links are
/// disabled (`profile_part_disabled`, F312).
pub(super) async fn set_links(
    context: &Context,
    caller: Caller,
    links: ProfileLinks,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let outcome = context
        .database
        .call(move |db| parts::change_links(db, user, &links))
        .await
        .map_err(internal)??;
    announce(context, user, outcome).await
}

/// `clear_tagline` (F296, F598): the right first, then the target.
pub(super) async fn clear_tagline(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let moderation = (caller.user_id, target);
    let outcome = context
        .run_against(moderation, Gesture::ClearProfile, move |db| {
            parts::clear_tagline(db, target)
        })
        .await?;
    if outcome == Outcome::Changed {
        tracing::info!(
            "tagline of user {target} removed by user {}",
            caller.user_id
        );
    }
    announce(context, target, outcome).await?;
    moderated(
        context,
        caller,
        target,
        outcome,
        ProfileModeration::TaglineCleared,
    )
    .await
}

/// `remove_link` (F296, F598): the right first, then the target, then
/// the link (`not_found` if absent).
pub(super) async fn remove_link(
    context: &Context,
    caller: Caller,
    target: UserId,
    link: ProfileLink,
) -> Result<(), ErrorCode> {
    let moderation = (caller.user_id, target);
    context
        .run_against(moderation, Gesture::ClearProfile, move |db| {
            parts::remove_link(db, target, &link)
        })
        .await?;
    tracing::info!("link of user {target} removed by user {}", caller.user_id);
    announce(context, target, Outcome::Changed).await?;
    let action = ProfileModeration::LinkRemoved;
    moderated(context, caller, target, Outcome::Changed, action).await
}

/// `profile_changed` to every session that may read the profile, if it
/// changed.
async fn announce(context: &Context, user_id: UserId, outcome: Outcome) -> Result<(), ErrorCode> {
    match outcome {
        Outcome::Unchanged => Ok(()),
        Outcome::Changed => {
            let message = ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id });
            let sent = context.hub.broadcast(Scope::Card(user_id), message).await;
            sent.map_err(internal)
        }
    }
}

/// `profile_moderated` to the target alone, after `profile_changed`, if
/// connected and if they did not do it themselves (F296); nothing is kept
/// for an offline target (L6).
async fn moderated(
    context: &Context,
    caller: Caller,
    target: UserId,
    outcome: Outcome,
    action: ProfileModeration,
) -> Result<(), ErrorCode> {
    match (outcome, Ownership::of(caller.user_id, target)) {
        (Outcome::Unchanged, _) | (Outcome::Changed, Ownership::Own) => Ok(()),
        (Outcome::Changed, Ownership::Others) => {
            let message = ServerMessage::Profile(ProfileEvent::ProfileModerated { action });
            let sent = context.hub.send_to(target, message).await;
            sent.map_err(internal)
        }
    }
}
