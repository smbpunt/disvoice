//! Voice on screen: active channel all servers combined (F07), link
//! state, microphone and headset buttons as icons (F21, F139), participants and
//! who speaks (F25), their microphone/headset state and the cut by an admin
//! (F109, F140), and the priority speaker (F439).

use disvoice_protocol::{ChannelId, SelfVoice, UserId};

use super::super::intent::CardTarget;
use super::super::model::{AppModel, mic_lock};
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::call::{Presence, status};
use super::{
    ControlsView, IconTone, ParticipantIcon, ParticipantView, SpeakingView, VoiceBarView,
    VoiceIcon, VoiceLinkView,
};
use crate::audio::MuteState;
use crate::i18n::{Lang, VoiceLabel, VoiceText};
use crate::servers::{ConnectionStatus, ServerId, VoiceStatus};
use crate::state::{MicLock, ServerState};

/// Active voice channel and the state of its link.
pub(super) fn bar(model: &AppModel, states: &dyn ServerStates) -> Option<VoiceBarView> {
    let (server, channel) = states.active_voice()?;
    let slot = model.slot(server)?;
    let state = states.state(server);
    let lang = model.lang();
    let channel_name = channel_name(state, channel, lang);
    let server_name = super::server_items::name(slot, state);
    let reconnecting = matches!(slot.status, ConnectionStatus::Reconnecting { .. });
    let link = if reconnecting {
        VoiceLinkView::Reconnecting
    } else {
        link(model.voice_links.get(&server), channel)
    };
    let place = VoiceText::Place {
        channel: channel_name,
        server: server_name,
    };
    Some(VoiceBarView {
        server,
        channel,
        place: place.text(lang),
        link,
        status: VoiceLabel::Link(link).text(lang).to_owned(),
    })
}

/// Voice channel I am in, seen from `server`: its name alone, "channel /
/// server" when it is on another one (F577).
pub(super) fn beside(
    model: &AppModel,
    server: ServerId,
    states: &dyn ServerStates,
) -> Option<String> {
    let (at, channel) = states.active_voice()?;
    if at == server {
        return Some(channel_name(states.state(at), channel, model.lang()));
    }
    bar(model, states).map(|bar| bar.place)
}

fn channel_name(state: Option<&ServerState>, channel: ChannelId, lang: Lang) -> String {
    state.and_then(|state| state.channel(channel)).map_or_else(
        || VoiceLabel::UnnamedChannel.text(lang).to_owned(),
        |channel| channel.name.to_string(),
    )
}

fn link(status: Option<&VoiceStatus>, channel: ChannelId) -> VoiceLinkView {
    match status {
        Some(VoiceStatus::Connected(current)) if *current == channel => VoiceLinkView::Connected,
        Some(VoiceStatus::Interrupted(_)) => VoiceLinkView::Reconnecting,
        Some(VoiceStatus::Unreachable(_)) => VoiceLinkView::Unreachable,
        Some(
            VoiceStatus::Joining(_)
            | VoiceStatus::Connected(_)
            | VoiceStatus::Left
            | VoiceStatus::Refused(..),
        )
        | None => VoiceLinkView::Connecting,
    }
}

/// Microphone and headset buttons (F21, F139); as long as an admin has cut the
/// microphone in the active voice, or I may only listen there, the microphone
/// button is inactive and says why (F109, F605).
pub(super) fn controls(model: &AppModel, states: &dyn ServerStates) -> ControlsView {
    let mute = model.prefs.audio.mute;
    let mic_lock = mic_lock(states);
    let lang = model.lang();
    let mic_hint = mic_lock.map_or(VoiceLabel::MicHint(mute), VoiceLabel::MicLocked);
    let (mic_icon, deafen_icon) = control_icons(mute, mic_lock.is_some());
    ControlsView {
        mic_muted: !mute.transmits() || mic_lock.is_some(),
        mic_lock,
        deafened: !mute.plays(),
        mic_hint: mic_hint.text(lang).to_owned(),
        deafen_hint: VoiceLabel::DeafenHint(mute).text(lang).to_owned(),
        mic_icon,
        deafen_icon,
        unheard: super::unheard::alert(model),
    }
}

/// Icons of my microphone and headset buttons (F139): the microphone is crossed out as soon
/// as it is cut, by me, by the headset, by an admin or by the channel (`locked`).
pub(super) fn control_icons(mute: MuteState, locked: bool) -> (VoiceIcon, VoiceIcon) {
    let mic = if mute.transmits() && !locked {
        VoiceIcon::Mic
    } else {
        VoiceIcon::MicOff
    };
    let deafen = if mute.plays() {
        VoiceIcon::Headphones
    } else {
        VoiceIcon::HeadphoneOff
    };
    (mic, deafen)
}

/// Icons to the right of a participant's name (F140): coral crossed-out headset
/// if they cut their headset, otherwise coral crossed-out microphone if they cut their
/// microphone; red crossed-out microphone if cut by an admin, which replaces the
/// coral microphone and adds to the coral headset; muted crossed-out microphone,
/// in the same place, for whoever only listens (F605). Unknown state: nothing
/// chosen by them.
pub(super) fn participant_icons(
    self_voice: Option<SelfVoice>,
    mic_lock: Option<MicLock>,
) -> Vec<ParticipantIcon> {
    let muted = |icon| ParticipantIcon {
        icon,
        tone: IconTone::SelfMuted,
    };
    let own = match self_voice {
        Some(SelfVoice::Deafened) => Some(muted(VoiceIcon::HeadphoneOff)),
        Some(SelfVoice::Muted) if mic_lock.is_none() => Some(muted(VoiceIcon::MicOff)),
        Some(SelfVoice::Muted | SelfVoice::Open | SelfVoice::Unknown) | None => None,
    };
    let locked = mic_lock.map(|lock| ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: lock.tone(),
    });
    own.into_iter().chain(locked).collect()
}

/// Does the place that draws the participants mark a priority speaker?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PriorityMark {
    /// Channel list and call view (F439).
    Shown,
    /// Home (F440): they simply speak.
    Hidden,
}

/// Silent, speaking or priority speaker. The server tells it only to those
/// present in the channel: from elsewhere, nobody speaks (F171, F440).
fn speaking(state: &ServerState, user: UserId, mark: PriorityMark) -> SpeakingView {
    match mark {
        PriorityMark::Shown if state.is_priority_speaker(user) => SpeakingView::Priority,
        PriorityMark::Shown | PriorityMark::Hidden => {
            if state.is_speaking(user) {
                SpeakingView::Speaking
            } else {
                SpeakingView::Silent
            }
        }
    }
}

/// Megaphone of a priority speaker, before the other icons (F439).
fn priority_icon(speaking: SpeakingView) -> Option<ParticipantIcon> {
    match speaking {
        SpeakingView::Priority => Some(ParticipantIcon {
            icon: VoiceIcon::Megaphone,
            tone: IconTone::Accent,
        }),
        SpeakingView::Speaking | SpeakingView::Silent => None,
    }
}

/// Participants of a voice channel (F12), who speaks (F25), their state
/// microphone/headset (F140) and the state under their name in the call view
/// (F181). The local volume (F24) is no longer displayed next to the name (F141):
/// it is set in the card.
pub(super) fn participants(
    model: &AppModel,
    state: &ServerState,
    (server, channel): (ServerId, ChannelId),
    mark: PriorityMark,
) -> Vec<ParticipantView> {
    let lang = model.lang();
    state
        .voice_participants(channel)
        .into_iter()
        .map(|user| {
            let name = nickname(state, user);
            let presence = Presence {
                me: user == state.user_id(),
                speaking: speaking(state, user, mark),
                self_voice: state.self_voice(user),
                mic_lock: state.mic_lock(user),
                sharing: state
                    .shares()
                    .iter()
                    .any(|share| share.user_id == user && share.channel_id == channel),
            };
            ParticipantView {
                user,
                card: CardTarget::new(server, user),
                label: if presence.me {
                    VoiceText::Me(name.clone()).text(lang)
                } else {
                    name.clone()
                },
                monogram: Monogram::of(&name),
                photo: model.photo_key(state, (server, user), None),
                name,
                speaking: presence.speaking,
                mic_lock: presence.mic_lock,
                me: presence.me,
                icons: priority_icon(presence.speaking)
                    .into_iter()
                    .chain(participant_icons(presence.self_voice, presence.mic_lock))
                    .collect(),
                status: status(presence),
            }
        })
        .collect()
}

/// Nickname of an online user, otherwise their identifier.
pub(crate) fn nickname(state: &ServerState, user: UserId) -> String {
    state
        .users()
        .iter()
        .find(|online| online.user_id == user)
        .map_or_else(|| format!("#{user}"), |online| online.nickname.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIC_CORAL: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::SelfMuted,
    };
    const HEADPHONE_CORAL: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::HeadphoneOff,
        tone: IconTone::SelfMuted,
    };
    const MIC_RED: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::Alert,
    };
    const MIC_MUTED: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::Muted,
    };

    /// F140, R5: none, coral microphone, coral headset, red microphone, coral headset
    /// and red microphone; the red microphone replaces the coral microphone, and
    /// the muted one of whoever only listens does too (F605).
    #[test]
    fn participant_icons_for_every_combination() {
        use MicLock::{Admin, ListenOnly};
        let cases = [
            (None, None, vec![]),
            (Some(SelfVoice::Open), None, vec![]),
            (Some(SelfVoice::Muted), None, vec![MIC_CORAL]),
            (Some(SelfVoice::Deafened), None, vec![HEADPHONE_CORAL]),
            (None, Some(Admin), vec![MIC_RED]),
            (Some(SelfVoice::Open), Some(Admin), vec![MIC_RED]),
            (Some(SelfVoice::Muted), Some(Admin), vec![MIC_RED]),
            (
                Some(SelfVoice::Deafened),
                Some(Admin),
                vec![HEADPHONE_CORAL, MIC_RED],
            ),
            (None, Some(ListenOnly), vec![MIC_MUTED]),
            (Some(SelfVoice::Open), Some(ListenOnly), vec![MIC_MUTED]),
            (Some(SelfVoice::Muted), Some(ListenOnly), vec![MIC_MUTED]),
            (
                Some(SelfVoice::Deafened),
                Some(ListenOnly),
                vec![HEADPHONE_CORAL, MIC_MUTED],
            ),
        ];
        for (self_voice, mic_lock, expected) in cases {
            assert_eq!(
                participant_icons(self_voice, mic_lock),
                expected,
                "{self_voice:?}, {mic_lock:?}"
            );
        }
    }

    /// F139: microphone crossed out if cut by me, by the headset or by an
    /// admin; headset crossed out if cut.
    #[test]
    fn control_icons_for_every_combination() {
        use VoiceIcon::{HeadphoneOff, Headphones, Mic, MicOff};
        let cases = [
            (MuteState::Open, false, (Mic, Headphones)),
            (MuteState::MicMuted, false, (MicOff, Headphones)),
            (MuteState::Deafened, false, (MicOff, HeadphoneOff)),
            (MuteState::Open, true, (MicOff, Headphones)),
            (MuteState::MicMuted, true, (MicOff, Headphones)),
            (MuteState::Deafened, true, (MicOff, HeadphoneOff)),
        ];
        for (mute, locked, expected) in cases {
            assert_eq!(control_icons(mute, locked), expected, "{mute:?}");
        }
    }
}
