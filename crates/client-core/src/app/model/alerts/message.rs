//! Sound of a received message (F360), pure rule: a message plays a
//! single sound, "Direct message" in a conversation, otherwise "Mention" if
//! it mentions me or replies to me (F115, F215), otherwise "Message".
//! Whether the message plays a sound at all (level of the place, window in
//! front, blocked author) is decided before, and whether this sound is
//! played by `cue_allowed`.

use crate::audio::CueKind;

/// Where a message arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessagePlace {
    /// A channel of the server.
    Channel,
    /// A direct conversation, between two or in a group.
    Conversation,
}

/// Is the message addressed to me: does it mention me or reply to one of
/// my messages (F115, F215)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Addressing {
    /// It mentions me or replies to me.
    Me,
    /// Ordinary message.
    Others,
}

/// The single sound of a message (F360; S2 of `docs/v1.8/decisions.md`).
pub(crate) fn message_cue(place: MessagePlace, addressing: Addressing) -> CueKind {
    match (place, addressing) {
        (MessagePlace::Conversation, Addressing::Me | Addressing::Others) => CueKind::DirectMessage,
        (MessagePlace::Channel, Addressing::Me) => CueKind::Mention,
        (MessagePlace::Channel, Addressing::Others) => CueKind::Message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F360, S2: "Direct message" before "Mention", "Mention" before
    /// "Message"; never two sounds.
    #[test]
    fn a_message_plays_one_cue_in_order() {
        use Addressing::{Me, Others};
        use MessagePlace::{Channel, Conversation};
        assert_eq!(message_cue(Conversation, Me), CueKind::DirectMessage);
        assert_eq!(message_cue(Conversation, Others), CueKind::DirectMessage);
        assert_eq!(message_cue(Channel, Me), CueKind::Mention);
        assert_eq!(message_cue(Channel, Others), CueKind::Message);
    }
}
