//! Voice actions of a member's card (F108, F110, F111, F310): cut or
//! restore their microphone, for a member seen connected; move them to
//! another voice channel and remove them from voice, while they are in
//! voice. Built only when the card offers them (`member_card::rights`).

use disvoice_protocol::{ChannelId, ChannelKind, ServerMute, UserId};

use super::super::intent::{Intent, Moderation};
use crate::i18n::{Lang, VoiceLabel, VoiceText};
use crate::state::ServerState;

/// Moderation menu action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationAction {
    /// Button label.
    pub label: String,
    /// Click action.
    pub intent: Intent,
}

/// Voice actions on a member, for an admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationView {
    /// Cut or restore their microphone (F108).
    pub mute: ModerationAction,
    /// Move them to each of the other voice channels (F110), reserved
    /// ones included; empty out of voice.
    pub moves: Vec<ModerationAction>,
    /// Remove them from voice (F111); absent out of voice.
    pub remove: Option<ModerationAction>,
}

/// Voice actions on `user`; `voice`: the channel they are in, when moving
/// and removing are offered.
pub(super) fn menu(
    state: &ServerState,
    user: UserId,
    voice: Option<ChannelId>,
    lang: Lang,
) -> ModerationView {
    let mute = if state.is_server_muted(user) {
        action(
            VoiceLabel::ServerUnmute.text(lang),
            Moderation::ServerMute(user, ServerMute::Unmuted),
        )
    } else {
        action(
            VoiceLabel::ServerMute.text(lang),
            Moderation::ServerMute(user, ServerMute::Muted),
        )
    };
    let Some(current) = voice else {
        return ModerationView {
            mute,
            moves: Vec::new(),
            remove: None,
        };
    };
    let moves = state
        .channels()
        .iter()
        .filter(|channel| matches!(channel.kind, ChannelKind::Voice { .. }))
        .filter(|channel| channel.id != current)
        .map(|channel| {
            action(
                &VoiceText::MoveTo(channel.name.to_string()).text(lang),
                Moderation::Move(user, channel.id),
            )
        })
        .collect();
    let remove = Some(action(
        VoiceLabel::RemoveFromVoice.text(lang),
        Moderation::RemoveFromVoice(user),
    ));
    ModerationView {
        mute,
        moves,
        remove,
    }
}

fn action(label: &str, moderation: Moderation) -> ModerationAction {
    ModerationAction {
        label: label.to_owned(),
        intent: Intent::Moderate(moderation),
    }
}
