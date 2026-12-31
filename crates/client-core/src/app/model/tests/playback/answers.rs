//! What the server answers to the commands of the chat (F519, F520).

use crate::state::Role;
use disvoice_protocol::{
    ErrorCode, FeatureState, PlaybackCount, PlaybackEvent, PlaybackFailure, QueuePlace, RequestId,
    ServerMessage,
};

use super::super::alerts::notice;
use super::commands::{LINK, chatting, draft, enter, features};
use super::*;
use crate::app::command::{Asked, Purpose};
use crate::servers::RequestError;

/// Launches a video, and answers it.
fn launched(rig: &mut Rig, answer: Result<PlaybackEvent, RequestError>) -> Option<String> {
    answered(rig, &format!("!watch {LINK}"), answer)
}

/// Writes this command, which launches, and answers it.
fn answered(
    rig: &mut Rig,
    text: &str,
    answer: Result<PlaybackEvent, RequestError>,
) -> Option<String> {
    let commands = enter(rig, text);
    let [
        Command::Ask {
            asked: Asked::Launch(ticket),
            ..
        },
    ] = commands.as_slice()
    else {
        panic!("a launch expected, got {commands:?}");
    };
    let answer = (Asked::Launch(*ticket), answer.map(ServerMessage::Playback));
    let states = &rig.harness.states;
    rig.harness.model.reply_arrived(A, answer, states);
    notice(&rig.harness)
}

fn added(position: u64, added: u64, requested: u32) -> PlaybackEvent {
    PlaybackEvent::PlaybackQueued {
        request_id: RequestId(1),
        position: QueuePlace::new(position).unwrap(),
        added: PlaybackCount::new(added).unwrap(),
        requested,
    }
}

/// F519, F520: what a launch became is said to me, and its text does not come
/// back.
#[test]
fn a_launch_says_what_it_became() {
    let mut rig = chatting(Role::Member);
    let said = launched(&mut rig, Ok(added(2, 1, 1)));
    assert_eq!(said.as_deref(), Some("Ajouté à la file, en position 2"));
    let said = launched(&mut rig, Ok(added(4, 20, 32)));
    let part = "20 ajoutés sur 32, à partir de la position 4";
    assert_eq!(said.as_deref(), Some(part));
    let failed = |reason| PlaybackEvent::PlaybackFailed {
        request_id: RequestId(1),
        reason,
    };
    let said = launched(&mut rig, Ok(failed(PlaybackFailure::Live)));
    assert_eq!(said.as_deref(), Some("Un direct ne peut pas être lancé"));
    let said = launched(&mut rig, Ok(failed(PlaybackFailure::NoLongerAllowed)));
    assert!(said.unwrap().starts_with("Rien n'est lancé"));
    let refused = RequestError::Rejected(ErrorCode::Forbidden);
    let said = launched(&mut rig, Err(refused));
    assert!(said.unwrap().starts_with("Le droit de ce canal vocal"));
    assert_eq!(draft(&rig), "", "the request had left");
}

/// F564: while YouTube refuses, the answer says how long to wait, and the queue
/// stays.
#[test]
fn a_launch_while_youtube_refuses_says_how_long_to_wait() {
    let mut rig = chatting(Role::Member);
    features(&mut rig, FeatureState::Enabled, FeatureState::Enabled);
    let retry_in_ms = disvoice_protocol::RetryDelay::new(9 * 60_000 + 1).unwrap();
    let refused = PlaybackEvent::PlaybackFailed {
        request_id: RequestId(1),
        reason: PlaybackFailure::YoutubeRefuses { retry_in_ms },
    };
    for text in [LINK, "https://www.youtube.com/playlist?list=PLqW3eRtY"] {
        let said = answered(&mut rig, &format!("!play {text}"), Ok(refused.clone()));
        let wait = "YouTube refuse les demandes pour le moment. Réessayez dans 10 minutes.";
        assert_eq!(said.as_deref(), Some(wait));
        assert_eq!(draft(&rig), "", "the request had left");
    }
}

/// D7: what starts at once is said by its message in the chat only; a playlist
/// still says how much of it was added.
#[test]
fn what_starts_at_once_says_nothing() {
    let mut rig = chatting(Role::Member);
    assert_eq!(launched(&mut rig, Ok(added(0, 1, 1))), None);
    assert_eq!(draft(&rig), "", "the request had left");
    let said = launched(&mut rig, Ok(added(0, 4, 4)));
    assert_eq!(said.as_deref(), Some("4 ajoutés sur 4"));
}

/// The text comes back only if nothing left.
#[test]
fn a_command_that_never_left_gives_its_text_back() {
    let mut rig = chatting(Role::Admin);
    let said = launched(&mut rig, Err(RequestError::NotConnected));
    assert!(said.unwrap().starts_with("Lancement impossible"));
    assert_eq!(draft(&rig), format!("!watch {LINK}"));
    rig.play(7);
    for (error, kept) in [
        (RequestError::NotConnected, "!skip"),
        (RequestError::Rejected(ErrorCode::Forbidden), ""),
    ] {
        let commands = enter(&mut rig, "!skip");
        let [
            Command::Request {
                purpose: purpose @ Purpose::PlaybackOrder(Some(_)),
                ..
            },
        ] = commands.as_slice()
        else {
            panic!("an order expected, got {commands:?}");
        };
        let states = &rig.harness.states;
        let model = &mut rig.harness.model;
        model.request_answered(A, purpose.clone(), Err(error), states);
        assert!(notice(&rig.harness).is_some());
        assert_eq!(draft(&rig), kept);
    }
}
