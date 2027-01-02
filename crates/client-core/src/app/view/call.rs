//! Call view (F181): the voice room one is in, its participants
//! large (small under a watched share, F185) and a single state under
//! each name; online members (F183) and "In voice · {room}".

use disvoice_protocol::{ChannelId, SelfVoice, Status};

use super::super::intent::CardTarget;
use super::super::model::AppModel;
use super::super::monogram::Monogram;
use super::super::palette::NamedColor;
use super::super::states::ServerStates;
use super::voice::PriorityMark;
use super::{
    CallStatus, CallView, MemberView, MembersView, MosaicView, SpeakingView, WebcamsView, banner,
    music_card, playback, voice, watch,
};
use crate::i18n::{Lang, VoiceLabel, VoiceText};
use crate::servers::ServerId;
use crate::state::{MicLock, ServerState};

/// What is known of a participant to choose their state (F181).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Presence {
    /// It is me.
    pub(super) me: bool,
    /// They speak (F25), with priority or not (F439).
    pub(super) speaking: SpeakingView,
    /// Microphone and headset they announce (F140), unknown before the announcement.
    pub(super) self_voice: Option<SelfVoice>,
    /// Microphone cut by an admin (F108), or listening only (F605).
    pub(super) mic_lock: Option<MicLock>,
    /// They share their screen in this room (F117).
    pub(super) sharing: bool,
}

/// A single state under the name, by priority: cut by an admin, listening
/// only, headset muted, microphone muted, share, speaking, you, otherwise listening. A cut
/// comes before everything because it says why they cannot be heard; the
/// share comes before speech, which the ring already shows.
pub(super) fn status(presence: Presence) -> CallStatus {
    match presence.mic_lock {
        Some(MicLock::Admin) => return CallStatus::AdminMuted,
        Some(MicLock::ListenOnly) => return CallStatus::ListenOnly,
        None => {}
    }
    match presence.self_voice {
        Some(SelfVoice::Deafened) => return CallStatus::Deafened,
        Some(SelfVoice::Muted) => return CallStatus::Muted,
        Some(SelfVoice::Open | SelfVoice::Unknown) | None => {}
    }
    if presence.sharing {
        CallStatus::Sharing
    } else if presence.speaking.is_speaking() {
        CallStatus::Speaking
    } else if presence.me {
        CallStatus::You
    } else {
        CallStatus::Listening
    }
}

/// Call view of the voice room `channel` (F181), with the videos
/// watched in it (F185, F461), the webcams (F478) and what it plays (F527).
pub(super) fn view(
    model: &AppModel,
    (state, states): (&ServerState, &dyn ServerStates),
    (server, channel): (ServerId, ChannelId),
    (mosaic, webcams): (Option<MosaicView>, WebcamsView),
) -> CallView {
    let lang = model.lang();
    let participants = voice::participants(model, state, (server, channel), PriorityMark::Shown);
    CallView {
        channel,
        title: channel_name(state, channel)
            .unwrap_or_else(|| VoiceLabel::UnnamedChannel.text(lang).to_owned()),
        count: participants.len().to_string(),
        participants,
        mosaic,
        webcams,
        music: music_card::mark(model, state, (server, channel)),
        video: banner::in_call(model, states),
        watch: watch::view(model, states, (server, channel)),
        music_lost: playback::music_lost(model, (server, channel)),
    }
}

/// Online members (F183), by nickname ignoring case, with the voice room
/// they are in and their status (F285); mine is `me`, my status of the
/// moment, which the server does not send back to me. The server only
/// sends the connected and the visible: no offline or Invisible member
/// is shown (F286).
pub(super) fn members(
    model: &AppModel,
    state: &ServerState,
    server: ServerId,
    me: Status,
) -> MembersView {
    let lang = model.lang();
    let members: Vec<MemberView> = state
        .column()
        .into_iter()
        .map(|user| {
            let name = user.nickname.to_string();
            MemberView {
                user: user.user_id,
                card: CardTarget::new(server, user.user_id),
                monogram: Monogram::of(&name),
                photo: model.photo_key(state, (server, user.user_id), None),
                activity: state
                    .voice_channel_of(user.user_id)
                    .and_then(|channel| in_voice(state, channel, lang)),
                status: if user.user_id == state.user_id() {
                    me
                } else {
                    user.status
                },
                color: NamedColor::of(state.shown_role(user.user_id)),
                name,
                menu: None,
            }
        })
        .collect();
    MembersView {
        title: VoiceText::OnlineTitle(members.len()).text(lang),
        members,
    }
}

/// "In voice · {room}", if the room is known.
pub(super) fn in_voice(state: &ServerState, channel: ChannelId, lang: Lang) -> Option<String> {
    channel_name(state, channel).map(|name| VoiceText::InVoice(name).text(lang))
}

fn channel_name(state: &ServerState, channel: ChannelId) -> Option<String> {
    state
        .channels()
        .iter()
        .find(|known| known.id == channel)
        .map(|known| known.name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state added to a presence, and the expected displayed state.
    type Step = (fn(&mut Presence), CallStatus);

    /// From weakest to strongest.
    const STEPS: [Step; 7] = [
        (|p| p.me = true, CallStatus::You),
        (
            |p| p.speaking = SpeakingView::Speaking,
            CallStatus::Speaking,
        ),
        (|p| p.sharing = true, CallStatus::Sharing),
        (|p| p.self_voice = Some(SelfVoice::Muted), CallStatus::Muted),
        (
            |p| p.self_voice = Some(SelfVoice::Deafened),
            CallStatus::Deafened,
        ),
        (
            |p| p.mic_lock = Some(MicLock::ListenOnly),
            CallStatus::ListenOnly,
        ),
        (
            |p| p.mic_lock = Some(MicLock::Admin),
            CallStatus::AdminMuted,
        ),
    ];

    /// F181: each state alone gives its text; "Listening" with nothing, or
    /// microphone and headset open.
    #[test]
    fn each_presence_alone_gives_its_status() {
        assert_eq!(status(Presence::default()), CallStatus::Listening);
        let open = Presence {
            self_voice: Some(SelfVoice::Open),
            ..Presence::default()
        };
        assert_eq!(status(open), CallStatus::Listening);
        for (add, expected) in STEPS {
            let mut presence = Presence::default();
            add(&mut presence);
            assert_eq!(status(presence), expected, "{presence:?}");
        }
    }

    /// F181: the priority order, adding at each step a state of
    /// higher rank than all the previous ones: it is the one displayed.
    #[test]
    fn the_higher_status_wins() {
        let mut presence = Presence::default();
        for (add, expected) in STEPS {
            add(&mut presence);
            assert_eq!(status(presence), expected, "{presence:?}");
        }
    }

    /// F181: each pair of neighbouring states, alone: the strongest is displayed.
    /// "Shares their screen" also beats "You" without speech.
    #[test]
    fn each_neighbouring_pair_shows_the_stronger() {
        for pair in STEPS.windows(2) {
            let [(weaker, _), (stronger, expected)] = pair else {
                unreachable!("windows of two");
            };
            // Microphone then headset muted: the muted headset replaces the muted
            // microphone, as in the client.
            let mut presence = Presence::default();
            weaker(&mut presence);
            stronger(&mut presence);
            assert_eq!(status(presence), *expected, "{presence:?}");
        }
        let me_sharing = Presence {
            me: true,
            sharing: true,
            ..Presence::default()
        };
        assert_eq!(status(me_sharing), CallStatus::Sharing);
    }

    /// F181: "Speaking" in accent, like the ring; "Cut by an admin"
    /// in red, like its pictogram; the rest muted.
    #[test]
    fn each_status_has_its_tone() {
        use super::super::StatusTone;
        let tones = STEPS.map(|(_, status)| status.tone());
        assert_eq!(
            tones,
            [
                StatusTone::Muted,
                StatusTone::Accent,
                StatusTone::Muted,
                StatusTone::Muted,
                StatusTone::Muted,
                StatusTone::Muted,
                StatusTone::Alert,
            ]
        );
        assert_eq!(CallStatus::Listening.tone(), StatusTone::Muted);
    }

    /// F439: a priority speaker is "Speaking" under their name, like anyone
    /// who speaks; the ring and the megaphone tell them apart.
    #[test]
    fn a_priority_speaker_is_speaking() {
        let presence = Presence {
            me: true,
            speaking: SpeakingView::Priority,
            ..Presence::default()
        };
        assert_eq!(status(presence), CallStatus::Speaking);
    }

    /// An admin cuts the microphone of someone who speaks, shares and has muted
    /// their headset: "Cut by an admin" alone.
    #[test]
    fn admin_mute_hides_everything_else() {
        let presence = Presence {
            me: true,
            speaking: SpeakingView::Speaking,
            self_voice: Some(SelfVoice::Deafened),
            mic_lock: Some(MicLock::Admin),
            sharing: true,
        };
        assert_eq!(status(presence), CallStatus::AdminMuted);
    }
}
