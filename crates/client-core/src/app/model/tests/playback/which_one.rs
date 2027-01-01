//! Which one a command acts on (F514, F521): the music, the video, or a
//! question when both play and none is named.

use crate::state::Role;
use disvoice_protocol::{PlaybackAction, PlaybackMedia, PlaybackRequest, PlaybackState};

use super::commands::{chatting, composer, draft, enter, queued, refused};
use super::*;

const MUSIC: PlaybackMedia = PlaybackMedia::Music;
const VIDEO: PlaybackMedia = PlaybackMedia::Video;
const NOTHING: &str = "Rien n'est lancé dans votre canal vocal";
const NO_MUSIC: &str = "Aucune musique n'est lancée dans votre canal vocal";
const NO_VIDEO: &str = "Aucune vidéo n'est lancée dans votre canal vocal";

/// The commands that hold for both, with the value they need.
const COMMANDS: [(&str, &str); 8] = [
    ("!pause", ""),
    ("!resume", ""),
    ("!seek", "+30"),
    ("!skip", ""),
    ("!remove", "1"),
    ("!queue", ""),
    ("!stop", ""),
    ("!clear", ""),
];

/// In the chat, as an admin, with these playing; each has one item that waits:
/// music 7 then 17, video 8 then 18.
fn with(playing: &[(PlaybackMedia, PlaybackState)]) -> Rig {
    let mut rig = chatting(Role::Admin);
    let mut waiting = Vec::new();
    for (media, state) in playing {
        let id = first(*media);
        rig.changed(Some(current(item(id, *media, BOB), *state, 60)));
        waiting.push(item(id + 10, *media, BOB));
    }
    queued(&mut rig, &waiting);
    rig
}

fn first(media: PlaybackMedia) -> u64 {
    match media {
        PlaybackMedia::Music => 7,
        PlaybackMedia::Video => 8,
    }
}

/// `text` acts on `media`, and on it alone.
fn acts(rig: &mut Rig, text: &str, media: PlaybackMedia) {
    let commands = enter(rig, text);
    let [
        Command::Request {
            message: ClientMessage::Playback(request),
            ..
        },
    ] = commands.as_slice()
    else {
        let why = composer(rig).error;
        panic!("{text}: one request expected, got {commands:?}, {why:?}");
    };
    assert_eq!(draft(rig), "", "{text}");
    match request {
        PlaybackRequest::ControlPlayback { entry_id, action } => {
            let waits = matches!(action, PlaybackAction::Remove);
            let number = first(media) + if waits { 10 } else { 0 };
            assert_eq!(entry_id.get(), number, "{text}");
        }
        PlaybackRequest::StopPlayback { media: on, .. }
        | PlaybackRequest::ClearPlaybackQueue { media: on, .. } => {
            assert_eq!(*on, media, "{text}");
        }
        PlaybackRequest::FetchPlayback { .. } => {
            let open = rig.harness.model.side.shown.queue();
            assert_eq!(open, Some(((A, channel(SALON)), media)), "{text}");
        }
        other => panic!("{text}: {other:?}"),
    }
}

fn written(word: &str, named: &str, value: &str) -> String {
    let parts = [word, named, value].into_iter();
    let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
    parts.join(" ")
}

/// F514: nothing plays, named or not: nothing is sent.
#[test]
fn with_nothing_every_command_says_so() {
    let mut rig = with(&[]);
    for (word, value) in COMMANDS.into_iter().chain([("!speed", "2")]) {
        refused(&mut rig, &written(word, "", value), NOTHING);
        refused(&mut rig, &written(word, "vidéo", value), NO_VIDEO);
    }
    for (word, value) in COMMANDS {
        refused(&mut rig, &written(word, "musique", value), NO_MUSIC);
    }
}

/// F514: only one plays: it is the one, named or not; the other one named,
/// nothing is sent.
#[test]
fn with_one_every_command_acts_on_it() {
    for (media, named, other, why) in [
        (MUSIC, "musique", "vidéo", NO_VIDEO),
        (VIDEO, "video", "music", NO_MUSIC),
    ] {
        for (word, value) in COMMANDS {
            let mut rig = with(&[(media, PlaybackState::Playing)]);
            acts(&mut rig, &written(word, "", value), media);
            acts(&mut rig, &written(word, named, value), media);
            refused(&mut rig, &written(word, other, value), why);
        }
    }
}

/// F514: both play, even paused or watched by nobody: the command must say
/// which one, and acts on that one alone.
#[test]
fn with_both_every_command_asks_which_one() {
    for state in [
        PlaybackState::Playing,
        PlaybackState::Paused,
        // Nobody watches it.
        PlaybackState::Waiting,
        PlaybackState::Loading,
    ] {
        for (word, value) in COMMANDS {
            let mut rig = with(&[(MUSIC, PlaybackState::Playing), (VIDEO, state)]);
            let asks = format!(
                "Une musique et une vidéo sont en cours : précisez {word} musique ou {word} vidéo"
            );
            refused(&mut rig, &written(word, "", value), &asks);
            acts(&mut rig, &written(word, "musique", value), MUSIC);
            acts(&mut rig, &written(word, "vidéo", value), VIDEO);
        }
    }
}

/// F523: only a video has a speed: nothing to say more with both, and a music
/// has none.
#[test]
fn a_speed_is_that_of_the_video() {
    let music = "La vitesse ne se change que pour une vidéo";
    let playing = PlaybackState::Playing;
    let mut rig = with(&[(MUSIC, playing), (VIDEO, playing)]);
    acts(&mut rig, "!speed 2", VIDEO);
    acts(&mut rig, "!speed vidéo 2", VIDEO);
    refused(&mut rig, "!speed musique 2", music);
    let mut rig = with(&[(MUSIC, playing)]);
    refused(&mut rig, "!speed 2", music);
    refused(&mut rig, "!speed vidéo 2", NO_VIDEO);
    // Without a music, that is what is wrong.
    let mut rig = with(&[(VIDEO, playing)]);
    refused(&mut rig, "!speed musique 2", NO_MUSIC);
    refused(&mut with(&[]), "!speed musique 2", NO_MUSIC);
}

/// F514: each queue has its numbers, and `!clear` looks at that one alone.
#[test]
fn a_number_and_a_clear_are_those_of_the_queue_named() {
    let playing = PlaybackState::Playing;
    let mut rig = with(&[(MUSIC, playing), (VIDEO, playing)]);
    queued(&mut rig, &[item(20, VIDEO, BOB), item(21, VIDEO, BOB)]);
    let empty = "Rien à retirer de la file";
    refused(&mut rig, "!clear musique", empty);
    refused(&mut rig, "!remove musique 1", empty);
    refused(&mut rig, "!remove vidéo 3", "Pas de numéro 3 dans la file");
    let commands = enter(&mut rig, "!remove vidéo 2");
    assert!(
        matches!(
            commands.as_slice(),
            [Command::Request {
                message: ClientMessage::Playback(PlaybackRequest::ControlPlayback {
                    entry_id: on,
                    action: PlaybackAction::Remove,
                }),
                ..
            }] if *on == entry_id(21)
        ),
        "{commands:?}"
    );
}

/// F522, F524: the control is that of the one named, and a member is told
/// that stopping is not theirs before being asked which one.
#[test]
fn the_right_is_that_of_the_one_named() {
    let mut rig = chatting(Role::Member);
    let playing = PlaybackState::Playing;
    rig.changed(Some(current(item(7, MUSIC, ME), playing, 60)));
    rig.changed(Some(current(item(8, VIDEO, BOB), playing, 60)));
    acts(&mut rig, "!skip musique", MUSIC);
    let no_control =
        "Seuls la personne qui l'a demandé et ceux qui en ont le droit peuvent agir dessus";
    refused(&mut rig, "!skip vidéo", no_control);
    refused(&mut rig, "!stop", "Vous n'avez pas ce droit");
}
