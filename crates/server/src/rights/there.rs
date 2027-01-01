//! What someone does in a channel (F604, F605): one decision, that the real
//! requests, what a session is told it may do (`layout`) and « See as »
//! (`explain`) all share.

use disvoice_protocol::{ChannelAction, ChannelId, ChannelType, ErrorCode, UserId};

use super::{
    Action, ChannelPolicy, Decision, Denied, Place, RightsTable, Viewer, Why, WhyNot,
    can_read_chat, decide, direct,
};

/// What someone must be allowed in a channel before this (F605): nothing is done
/// where one does not see, and a file or `@tous` is something one writes (X199).
fn needed(action: ChannelAction) -> &'static [ChannelAction] {
    match action {
        ChannelAction::View => &[],
        ChannelAction::SendFiles | ChannelAction::MentionEveryone => {
            &[ChannelAction::View, ChannelAction::Write]
        }
        ChannelAction::Write
        | ChannelAction::React
        | ChannelAction::Speak
        | ChannelAction::Share
        | ChannelAction::Webcam
        | ChannelAction::Launch
        | ChannelAction::Control => &[ChannelAction::View],
    }
}

/// May `viewer` do this in this channel of the layout, and why (F604)? Without
/// what it needs, for the reason that this is missing. Invited to a voice that
/// they do not see, they speak there, even if their roles do not say so or if
/// they come to see it meanwhile (D80), and share, send a webcam, launch and
/// control as their roles say; they have nothing of its chat (X198).
pub(super) fn decide_there(
    viewer: Viewer,
    id: ChannelId,
    policy: &ChannelPolicy,
    action: ChannelAction,
) -> Decision {
    let listed = |action| decide(viewer.powers, policy.action(action));
    let guest = viewer.guest == Some(id);
    let decision = if guest && !action.exists_in(ChannelType::Text) {
        listed(action)
    } else {
        let mut needed = needed(action).iter().map(|needed| listed(*needed));
        let missing = needed.find(|decision| !decision.is_allowed());
        missing.unwrap_or_else(|| listed(action))
    };
    if guest && action == ChannelAction::Speak {
        let sees = listed(ChannelAction::View).is_allowed();
        if !(sees && decision.is_allowed()) {
            return Decision::Allowed(Why::Moved);
        }
    }
    decision
}

/// Is it seeing the channel that is missing, for another action?
pub(super) fn is_hidden(asked: ChannelAction, why: WhyNot) -> bool {
    asked != ChannelAction::View && missing(why) == Some(ChannelAction::View)
}

/// The action whose list does not name them.
fn missing(why: WhyNot) -> Option<ChannelAction> {
    if let WhyNot::NotListed { action, .. } = why {
        Some(action)
    } else {
        None
    }
}

/// Authorizes `viewer` to do this in a place set by `policy`, which is this
/// channel, or a conversation that they take part in: there, their roles give
/// nothing (F316, F326). The refusal is that of what is missing: a channel that
/// they do not see answers as one that does not exist, whatever they ask (F74).
pub(crate) fn authorize_there(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
    action: ChannelAction,
) -> Result<(), Denied> {
    let decision = match policy.place {
        Place::Layout => decide_there(viewer, channel, &policy, action),
        Place::Conversation(_) => direct::decide(policy.action(action)),
    };
    let refused = |why| {
        let asked = match missing(why).unwrap_or(action) {
            ChannelAction::View => hidden_action(viewer, channel, policy),
            missing => policy.action(missing),
        };
        Denied::action(asked, why)
    };
    decision.or_refuse(refused).map(|_| ())
}

/// What is refused to `viewer` in a channel that they do not see: seeing it,
/// or, for a voice guest, who knows that it exists, its chat (F110). Only for
/// the requests that name the channel; those that target a message go through
/// `can_read_message`.
pub(super) fn hidden_action(viewer: Viewer, channel: ChannelId, policy: ChannelPolicy) -> Action {
    if viewer.guest == Some(channel) && !can_read_chat(viewer, policy) {
        Action::GuestChat
    } else {
        policy.action(ChannelAction::View)
    }
}

/// Authorizes `viewer` to read the chat of this channel, or of a conversation
/// that they take part in.
pub(crate) fn authorize_chat(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
) -> Result<(), Denied> {
    authorize_there(viewer, channel, policy, ChannelAction::View)
}

/// Someone in a voice channel, or about to be, and whether they are its guest
/// (F110).
pub(crate) type Occupant = (UserId, bool);

impl RightsTable {
    /// Authorizes this occupant of a voice channel to do this there;
    /// `not_found` or `invalid_state` for the channel first, as
    /// [`RightsTable::voice_channel`] says.
    pub(super) fn authorize_inside(
        &self,
        (user, guest): Occupant,
        id: ChannelId,
        action: ChannelAction,
    ) -> Result<(), ErrorCode> {
        let policy = self.voice_channel(id)?.policy;
        let powers = self.powers_of(user);
        let unknown = Denied::action(policy.action(action), WhyNot::UnknownIdentity);
        let viewer = Viewer {
            powers: powers.ok_or(unknown)?,
            guest: guest.then_some(id),
        };
        Ok(authorize_there(viewer, id, policy, action)?)
    }

    /// Would `user` still be let send a file to this channel (F236, F607)?
    /// What is not a channel of the layout is a conversation, where whoever
    /// writes to nobody any more sends nothing (F603); the rest of it is not
    /// judged here.
    pub(crate) fn still_sends_files(&self, user: UserId, id: ChannelId) -> bool {
        self.powers_of(user)
            .is_some_and(|powers| match self.channel(id) {
                Some(channel) => {
                    super::authorize_files(Viewer::new(powers), id, channel.policy).is_ok()
                }
                None => super::direct::may_converse(powers).is_ok(),
            })
    }
}

#[cfg(test)]
mod tests;
