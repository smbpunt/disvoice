//! Whom a message designates: those who can read it, among those whom its
//! author knows (F112, F602).

use disvoice_protocol::{ChannelAction, ChannelId, MessageBody, MessageId};

use super::{MentionDirectory, MentionProfile};
use crate::chat::ChannelLookup;
use crate::chat::mentions::{Mentionable, Resolution, resolve};
use crate::members::{Reader, TraceReader, acquaintance_now};
use crate::rights::{self, ChannelPolicy, Place, authorize_in, sees_everybody};
use crate::roles::RolesReader;
use crate::storage::StoreError;

/// Mentions of `body`, message `id` of place `channel` set by `policy`,
/// written by `author`: only those who can read it are
/// kept (F112, F114, F116), the participants of a conversation only, where
/// nobody mentions everyone (F316); and the spans of its `@nickname` (F281).
/// The name of someone whom the author has no way to know stays text, as if
/// nobody had it (X206).
pub(super) fn mentions_of<S>(
    store: &S,
    author: Reader<'_>,
    body: Option<&MessageBody>,
    (channel, policy): (ChannelId, ChannelPolicy),
    id: MessageId,
) -> Result<Resolution, StoreError>
where
    S: MentionDirectory + ChannelLookup + RolesReader + TraceReader,
{
    let Some(body) = body.filter(|body| body.as_str().contains('@')) else {
        return Ok(Resolution::none());
    };
    let profiles = known_to(store, author, body.as_str())?;
    let seats = match policy.place {
        Place::Layout => Vec::new(),
        Place::Conversation(_) => store.seats(channel)?,
    };
    let known = profiles.iter().map(|profile| {
        let reader = (profile.user_id, profile.viewer);
        let policy = policy.reached(store.read_since(channel, profile.user_id)?);
        Ok(Mentionable {
            user_id: profile.user_id,
            nickname: &profile.nickname,
            can_read: rights::direct::can_read_in(policy, &seats, reader, id),
        })
    });
    let known: Vec<Mentionable<'_>> = known.collect::<Result<_, StoreError>>()?;
    let everyone = authorize_in(
        author.viewer.powers,
        policy,
        policy.action(ChannelAction::MentionEveryone),
    )
    .is_ok();
    Ok(resolve(body.as_str(), author.user, everyone, &known))
}

/// Those whom `author` may designate in `body`: everybody, for whoever sees the
/// members; otherwise those they know, sought only among the names written there.
fn known_to<S>(store: &S, author: Reader<'_>, body: &str) -> Result<Vec<MentionProfile>, StoreError>
where
    S: MentionDirectory + ChannelLookup + RolesReader + TraceReader,
{
    let profiles = store.mention_profiles()?;
    if sees_everybody(author.viewer.powers) {
        return Ok(profiles);
    }
    let fold = |text: &str| {
        text.chars()
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let body = fold(body);
    let mut known = Vec::new();
    for profile in profiles {
        let written = body.contains(&fold(&format!("@{}", profile.nickname.as_str())));
        if written && acquaintance_now(store, author, profile.user_id)?.is_named() {
            known.push(profile);
        }
    }
    Ok(known)
}
