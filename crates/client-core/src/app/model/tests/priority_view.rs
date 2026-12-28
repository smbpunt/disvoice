//! Priority speaker on screen (F439, F440): ring and megaphone in the list
//! of my channel and in the call view, on the others as on me; simply
//! "speaking" on the home. Plain ring of who speaks (F171, F181): wherever my
//! channel shows, nothing for the others.

use disvoice_protocol::{
    PriorityAttenuation, PriorityEvent, PriorityState, ServerMessage, SpeakingState,
    VoiceJoinReason, VoiceLeaveReason,
};

use super::alerts::voice_joined;
use super::call::{SERVER, call, in_call, salon_item};
use super::home::home;
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::view::{
    CallStatus, HomePage, IconTone, ParticipantIcon, ParticipantView, SpeakingView, VoiceIcon,
};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

const MEGAPHONE: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::Megaphone,
    tone: IconTone::Accent,
};

fn speaks(harness: &mut Harness, user_id: u64, state: SpeakingState) {
    harness.message(
        SERVER,
        ServerMessage::SpeakingChanged {
            user_id: user(user_id),
            channel_id: channel(SALON),
            state,
        },
    );
}

fn priority(harness: &mut Harness, user_id: u64, state: PriorityState) {
    let event = PriorityEvent::PrioritySpeakerChanged {
        user_id: user(user_id),
        channel_id: channel(SALON),
        state,
    };
    harness.message(SERVER, ServerMessage::Priority(event));
}

fn found(participants: Vec<ParticipantView>, user_id: u64) -> ParticipantView {
    participants
        .into_iter()
        .find(|participant| participant.user == user(user_id))
        .expect("participant")
}

/// Ring and icons of this user, the same in the list and in the call view.
fn drawn(harness: &Harness, user_id: u64) -> (SpeakingView, Vec<ParticipantIcon>) {
    let listed = found(salon_item(harness).participants, user_id);
    let in_view = found(call(harness).expect("call view").participants, user_id);
    assert_eq!(listed, in_view);
    (listed.speaking, listed.icons)
}

/// F439: the ring and the megaphone come and go with what the server tells,
/// on the others as on me; the others keep the plain ring.
#[test]
fn a_priority_speaker_of_my_channel_is_marked() {
    let mut harness = in_call();
    for (speaker, other) in [(BOB, ME), (ME, BOB)] {
        speaks(&mut harness, speaker, SpeakingState::Speaking);
        speaks(&mut harness, other, SpeakingState::Speaking);
        priority(&mut harness, speaker, PriorityState::Priority);
        assert_eq!(
            drawn(&harness, speaker),
            (SpeakingView::Priority, vec![MEGAPHONE])
        );
        assert_eq!(drawn(&harness, other), (SpeakingView::Speaking, vec![]));
        priority(&mut harness, speaker, PriorityState::Normal);
        assert_eq!(drawn(&harness, speaker), (SpeakingView::Speaking, vec![]));
    }
}

/// F439: a priority speaker who says nothing stays marked, and never reads
/// "Listening".
#[test]
fn a_silent_priority_speaker_stays_marked() {
    let mut harness = in_call();
    priority(&mut harness, BOB, PriorityState::Priority);
    assert_eq!(
        drawn(&harness, BOB),
        (SpeakingView::Priority, vec![MEGAPHONE])
    );
    let bob = found(call(&harness).expect("call view").participants, BOB);
    assert_eq!(bob.status, CallStatus::Speaking);
}

/// F437: at 0 % nothing is lowered, the ring and the megaphone stay.
#[test]
fn the_marks_stay_without_attenuation() {
    let mut harness = in_call();
    let event = PriorityEvent::PriorityAttenuationChanged {
        percent: PriorityAttenuation::from_percent(0).unwrap(),
    };
    harness.message(SERVER, ServerMessage::Priority(event));
    priority(&mut harness, BOB, PriorityState::Priority);
    assert_eq!(
        drawn(&harness, BOB),
        (SpeakingView::Priority, vec![MEGAPHONE])
    );
}

/// F171, F440: seen from outside the channel, nobody speaks, with priority or
/// not. The server tells nothing there; were it to, the client would still
/// show nothing.
#[test]
fn from_outside_the_channel_nobody_speaks() {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", disvoice_protocol::Role::Member);
    speaks(&mut harness, BOB, SpeakingState::Speaking);
    priority(&mut harness, BOB, PriorityState::Priority);
    let bob = found(salon_item(&harness).participants, BOB);
    assert_eq!((bob.speaking, bob.icons), (SpeakingView::Silent, vec![]));
}

/// X78, F171, F181: the ring of who speaks in my channel shows everywhere
/// this channel does: call view, list of the channels, home. Gone in the
/// middle of the sentence, or cut from the server, none stays lit.
#[test]
fn the_ring_shows_wherever_my_channel_does_until_i_leave() {
    let speaking = || {
        let mut harness = in_call();
        speaks(&mut harness, BOB, SpeakingState::Speaking);
        assert_eq!(drawn(&harness, BOB), (SpeakingView::Speaking, vec![]));
        harness.intent(Intent::OpenHome);
        assert_eq!(on_home(&harness), SpeakingView::Speaking);
        harness
    };
    let mut gone = speaking();
    gone.message(
        SERVER,
        ServerMessage::VoiceLeft {
            user_id: user(ME),
            channel_id: channel(SALON),
            reason: VoiceLeaveReason::Left,
        },
    );
    let mut cut = speaking();
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    cut.event(SERVER, ServerEventKind::Status(lost));
    for mut harness in [gone, cut] {
        let state = &harness.states.servers[&SERVER];
        assert!(!state.is_speaking(user(BOB)));
        harness.intent(Intent::SelectServer(SERVER));
        harness.message(SERVER, voice_joined(ME, SALON, VoiceJoinReason::Joined));
        let bob = found(salon_item(&harness).participants, BOB);
        assert_eq!(bob.speaking, SpeakingView::Silent, "not even once back");
    }
}

/// Bob on the card of his channel, on the home.
fn on_home(harness: &Harness) -> SpeakingView {
    match home(harness).page {
        HomePage::Calm(calm) => found(calm.live[0].faces.clone(), BOB).speaking,
        HomePage::Busy(busy) => panic!("calm home expected, got {busy:?}"),
    }
}

/// F440: nothing on the home, even for the channel I am in.
#[test]
fn the_home_never_marks_the_priority() {
    let mut harness = in_call();
    priority(&mut harness, BOB, PriorityState::Priority);
    harness.intent(Intent::OpenHome);
    let bob = |harness: &Harness| match home(harness).page {
        HomePage::Calm(calm) => found(calm.live[0].faces.clone(), BOB),
        HomePage::Busy(busy) => panic!("calm home expected, got {busy:?}"),
    };
    assert_eq!(bob(&harness).speaking, SpeakingView::Silent);
    speaks(&mut harness, BOB, SpeakingState::Speaking);
    let bob = bob(&harness);
    assert_eq!((bob.speaking, bob.icons), (SpeakingView::Speaking, vec![]));
}

/// F439: neither the start nor the end of a priority plays a sound, on the
/// others as on me.
#[test]
fn no_sound_tells_the_priority() {
    let mut harness = in_call();
    for speaker in [BOB, ME] {
        for state in [PriorityState::Priority, PriorityState::Normal] {
            let event = PriorityEvent::PrioritySpeakerChanged {
                user_id: user(speaker),
                channel_id: channel(SALON),
                state,
            };
            let commands = harness.message(SERVER, ServerMessage::Priority(event));
            let cue = |command: &Command| matches!(command, Command::Cue(_));
            assert!(!commands.iter().any(cue), "{speaker} {state:?}");
        }
    }
}
