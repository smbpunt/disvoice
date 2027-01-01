//! Whom a priority speaker lowers, in the plan of the audio chain (F433 to
//! F438): only from what the server of the active voice says.

use std::collections::BTreeSet;

use crate::state::Role;
use disvoice_protocol::{
    PriorityAttenuation, PriorityEvent, PriorityState, SelfVoice, ServerMessage, ServerMute,
    VoiceJoinReason,
};

use super::call::{SERVER, in_call};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::intent::Intent;
use crate::audio::{Duck, PriorityVoice};
use crate::servers::ServerId;

const CAROL: u64 = 77;

fn priority(harness: &mut Harness, server: ServerId, user_id: u64, state: PriorityState) {
    let event = PriorityEvent::PrioritySpeakerChanged {
        user_id: user(user_id),
        channel_id: channel(SALON),
        state,
    };
    harness.message(server, ServerMessage::Priority(event));
}

fn attenuation(harness: &mut Harness, server: ServerId, value: u32) {
    let percent = PriorityAttenuation::from_percent(value).unwrap();
    let event = PriorityEvent::PriorityAttenuationChanged { percent };
    harness.message(server, ServerMessage::Priority(event));
}

fn i_join(harness: &mut Harness, server: ServerId) {
    harness.message(
        server,
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute: ServerMute::Unmuted,
            self_voice: SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: VoiceJoinReason::Joined,
        },
    );
}

fn duck(harness: &Harness) -> Duck {
    let plan = harness.model.audio_plan(&harness.states);
    plan.expect("chain running").duck
}

fn others(percent: u32, except: &[u64]) -> Duck {
    Duck::Others {
        attenuation: PriorityAttenuation::from_percent(percent).unwrap(),
        except: except.iter().copied().map(user).collect::<BTreeSet<_>>(),
    }
}

/// F433, F434: nobody, one, then two priority speakers, all exempted; one
/// not known in the channel yet counts too.
#[test]
fn the_priority_speakers_of_my_channel_lower_the_others() {
    let mut harness = in_call();
    assert_eq!(duck(&harness), Duck::Off);
    priority(&mut harness, SERVER, BOB, PriorityState::Priority);
    assert_eq!(duck(&harness), others(70, &[BOB]));
    priority(&mut harness, SERVER, CAROL, PriorityState::Priority);
    assert_eq!(duck(&harness), others(70, &[BOB, CAROL]));
    priority(&mut harness, SERVER, BOB, PriorityState::Normal);
    assert_eq!(duck(&harness), others(70, &[CAROL]));
    priority(&mut harness, SERVER, CAROL, PriorityState::Normal);
    assert_eq!(duck(&harness), Duck::Off);
}

/// F434, F441: nothing is lowered here while the server says that I have the
/// priority, someone else having it or not; my key alone changes nothing.
#[test]
fn nothing_is_lowered_while_i_have_the_priority() {
    let mut harness = in_call();
    priority(&mut harness, SERVER, ME, PriorityState::Priority);
    assert_eq!(duck(&harness), Duck::Off);
    priority(&mut harness, SERVER, BOB, PriorityState::Priority);
    assert_eq!(duck(&harness), Duck::Off);
    priority(&mut harness, SERVER, ME, PriorityState::Normal);
    assert_eq!(duck(&harness), others(70, &[BOB]));

    harness.message(SERVER, crate::state::role::fixtures::my_role(Role::Admin));
    let on = PriorityVoice::On { press: 1 };
    let asked = harness.model.priority_voice_changed(on, &harness.states);
    assert_eq!(asked.len(), 1);
    assert_eq!(duck(&harness), others(70, &[BOB]), "asked, not granted yet");
}

/// F437, F438: the attenuation is the server's, followed at once.
#[test]
fn the_attenuation_follows_the_server() {
    let mut harness = in_call();
    priority(&mut harness, SERVER, BOB, PriorityState::Priority);
    for value in [100, 0, 30] {
        attenuation(&mut harness, SERVER, value);
        assert_eq!(duck(&harness), others(value, &[BOB]));
    }
}

/// F440: hung up, nothing is lowered, even where the chain runs for the
/// microphone level of the settings.
#[test]
fn nothing_is_lowered_outside_voice() {
    let mut harness = in_call();
    priority(&mut harness, SERVER, BOB, PriorityState::Priority);
    harness.intent(Intent::LeaveVoice);
    harness.intent(Intent::OpenSettings);
    assert_eq!(duck(&harness), Duck::Off);
}

/// F433: only the server of the active voice counts, for its priority
/// speakers as for its attenuation.
#[test]
fn another_server_lowers_nothing() {
    let mut harness = in_call();
    let other = ServerId(2);
    attenuation(&mut harness, SERVER, 90);
    priority(&mut harness, SERVER, BOB, PriorityState::Priority);
    // Voice taken on the other server, the first one not having said yet
    // that I left it.
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(other));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    i_join(&mut harness, other);
    assert_eq!(harness.states.voice, Some((other, channel(SALON))));
    assert_eq!(duck(&harness), Duck::Off);
    attenuation(&mut harness, other, 40);
    priority(&mut harness, other, CAROL, PriorityState::Priority);
    assert_eq!(duck(&harness), others(40, &[CAROL]));
}
