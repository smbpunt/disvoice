//! « Parler » taken away in voice, then given back (F605, F607): my greyed
//! microphone with its reason, what the others see, the audio chain.

use disvoice_protocol::{
    ServerMessage, ServerMute, SpeakingState, SpeechRight, VoiceJoinReason, VoiceLeaveReason,
};

use super::alerts::voice_left;
use super::call::{SERVER, call, in_call};
use super::unheard::{alert, with_bob_on_push_to_talk};
use super::{BOB, Harness, ME, SALON, channel, open_card, user};
use crate::app::intent::Intent;
use crate::app::view::{CallStatus, IconTone, ModalView, ParticipantIcon, VoiceIcon};
use crate::audio::{AdminMute, MuteState};
use crate::i18n::{Lang, VoiceLabel};
use crate::state::MicLock;

const MIC_GREY: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::MicOff,
    tone: IconTone::Muted,
};
const REASON: &str = "Vous n'avez pas le droit de parler dans ce canal";

fn speech(harness: &mut Harness, who: u64, state: SpeechRight) {
    harness.message(
        SERVER,
        ServerMessage::SpeechRightChanged {
            user_id: user(who),
            channel_id: channel(SALON),
            state,
        },
    );
}

fn mute(harness: &mut Harness, who: u64, state: ServerMute) {
    harness.message(
        SERVER,
        ServerMessage::ServerMuteChanged {
            user_id: user(who),
            state,
        },
    );
}

fn status(harness: &Harness, name: &str) -> (CallStatus, String) {
    let call = call(harness).expect("call view");
    let mut people = call.participants.into_iter();
    let found = people.find(|person| person.name == name).expect("present");
    let label = VoiceLabel::Status(found.status).text(Lang::Fr).to_owned();
    (found.status, label)
}

fn icons(harness: &Harness, name: &str) -> Vec<ParticipantIcon> {
    let groups = harness.server_view().groups.into_iter();
    let mut people = groups
        .flat_map(|group| group.channels)
        .flat_map(|channel| channel.participants);
    people.find(|person| person.name == name).unwrap().icons
}

fn gate(harness: &Harness) -> Option<AdminMute> {
    harness.model.audio_plan(&harness.states)?.admin_mute
}

/// F605, F607: my microphone closes at once, greyed with its reason; the press
/// changes nothing; given back, it is as I left it.
#[test]
fn my_microphone_is_greyed_while_i_only_listen() {
    let mut harness = in_call();
    assert_eq!(gate(&harness), Some(AdminMute::Free));
    speech(&mut harness, ME, SpeechRight::ListenOnly);
    let controls = harness.view().controls;
    assert_eq!(controls.mic_lock, Some(MicLock::ListenOnly));
    assert_eq!(controls.mic_hint, REASON);
    assert!(controls.mic_muted);
    assert_eq!(gate(&harness), Some(AdminMute::Muted));
    assert!(harness.intent(Intent::ToggleMic).is_empty());
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);

    speech(&mut harness, ME, SpeechRight::Allowed);
    let controls = harness.view().controls;
    assert!(controls.mic_lock.is_none() && !controls.mic_muted);
    assert_eq!(gate(&harness), Some(AdminMute::Free));
}

/// F605: the others see that one only listens, in the column, in the call and
/// on the card; a word in progress stops with the right.
#[test]
fn everyone_sees_who_only_listens() {
    let mut harness = in_call();
    harness.message(
        SERVER,
        ServerMessage::SpeakingChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state: SpeakingState::Speaking,
        },
    );
    assert_eq!(status(&harness, "bob").0, CallStatus::Speaking);
    speech(&mut harness, BOB, SpeechRight::ListenOnly);
    let listening = (CallStatus::ListenOnly, "Écoute seulement".to_owned());
    assert_eq!(status(&harness, "bob"), listening);
    assert_eq!(icons(&harness, "bob"), [MIC_GREY]);
    assert_eq!(harness.view().controls.mic_lock, None, "not mine");
    harness.intent(open_card(BOB));
    let Some(ModalView::MemberCard(card)) = harness.view().modal else {
        panic!("a card");
    };
    let line = ("Écoute seulement".to_owned(), IconTone::Muted);
    assert_eq!(card.mic_lock, Some(line));
    speech(&mut harness, BOB, SpeechRight::Allowed);
    assert_eq!(status(&harness, "bob").0, CallStatus::Listening);
    assert!(icons(&harness, "bob").is_empty());
}

/// F109, F605: the cut of an admin says more than the missing right, which
/// shows again when the cut is lifted.
#[test]
fn a_cut_comes_before_listening_only() {
    let mut harness = in_call();
    speech(&mut harness, ME, SpeechRight::ListenOnly);
    mute(&mut harness, ME, ServerMute::Muted);
    assert_eq!(harness.view().controls.mic_lock, Some(MicLock::Admin));
    mute(&mut harness, ME, ServerMute::Unmuted);
    assert_eq!(harness.view().controls.mic_lock, Some(MicLock::ListenOnly));
}

/// F605: the right is that of one channel: told on arrival, forgotten on the
/// way out.
#[test]
fn the_right_to_speak_belongs_to_the_channel() {
    let mut harness = in_call();
    speech(&mut harness, ME, SpeechRight::ListenOnly);
    harness.message(SERVER, voice_left(ME, SALON, VoiceLeaveReason::Left));
    assert_eq!(harness.view().controls.mic_lock, None);
    harness.message(
        SERVER,
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute: ServerMute::Unmuted,
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: SpeechRight::ListenOnly,
            reason: VoiceJoinReason::Joined,
        },
    );
    assert_eq!(harness.view().controls.mic_lock, Some(MicLock::ListenOnly));
}

/// F445: no gesture of mine would make me heard: no alert.
#[test]
fn nobody_hears_me_is_not_said_to_a_listener() {
    let mut harness = with_bob_on_push_to_talk();
    assert!(alert(&mut harness), "said to whoever may speak");
    let mut harness = with_bob_on_push_to_talk();
    speech(&mut harness, ME, SpeechRight::ListenOnly);
    assert!(!alert(&mut harness));
}

/// F605: someone of no role at all is no exception: only the word of the server
/// counts.
#[test]
fn a_visitor_allowed_to_speak_speaks() {
    use crate::state::role::fixtures::{roles_with, told};
    let mut harness = in_call();
    harness.message(SERVER, told(roles_with(&[])));
    assert_eq!(harness.view().controls.mic_lock, None);
    assert_eq!(gate(&harness), Some(AdminMute::Free));
    assert_eq!(harness.states.servers[&SERVER].mic_lock(user(ME)), None);
}
