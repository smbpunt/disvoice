//! Voice moderation menu of a participant's card (F108, F110,
//! F111): cut or restore their microphone, move them to another voice
//! channel, remove them from voice. Present for an admin only, never on
//! oneself.

use disvoice_protocol::{ChannelKind, ServerMute, UserId};

use super::super::intent::{Intent, Moderation};
use super::super::model::can_moderate;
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

/// Voice moderation menu of a participant, for an admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationView {
    /// Cut or restore their microphone (F108), whether in voice or not.
    pub mute: ModerationAction,
    /// Move them to each of the other voice channels (F110), reserved
    /// ones included; empty outside voice.
    pub moves: Vec<ModerationAction>,
    /// Remove them from voice (F111); absent outside voice.
    pub remove: Option<ModerationAction>,
}

/// Menu of `user` as seen by the user of `state`; `None` for a member
/// or on oneself.
pub(super) fn menu(state: &ServerState, user: UserId, lang: Lang) -> Option<ModerationView> {
    if !can_moderate(state, user) {
        return None;
    }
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
    let current = state.voice_channel_of(user);
    let moves = state
        .channels()
        .iter()
        .filter(|channel| matches!(channel.kind, ChannelKind::Voice { .. }))
        .filter(|channel| current.is_some_and(|current| current != channel.id))
        .map(|channel| {
            action(
                &VoiceText::MoveTo(channel.name.to_string()).text(lang),
                Moderation::Move(user, channel.id),
            )
        })
        .collect();
    let remove = current.map(|_| {
        action(
            VoiceLabel::RemoveFromVoice.text(lang),
            Moderation::RemoveFromVoice(user),
        )
    });
    Some(ModerationView {
        mute,
        moves,
        remove,
    })
}

fn action(label: &str, moderation: Moderation) -> ModerationAction {
    ModerationAction {
        label: label.to_owned(),
        intent: Intent::Moderate(moderation),
    }
}
