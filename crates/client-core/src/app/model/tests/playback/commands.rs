//! Commands written in the chat (F514, F516, F529), from the draft to the
//! request, and what the server answers.

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, DirectEvent, FeatureState, PlaybackAction, PlaybackMedia, PlaybackRequest,
    PlaybackSpeed, PlaybackState, PlaybackTarget, Role, ServerFeatures, ServerMessage,
    VoiceLeaveReason,
};

use super::super::alerts::voice_left;
use super::super::attach::attach;
use super::super::{DISCUSSION, message, message_id};
use super::*;
use crate::app::intent::{Field, ReplyIntent};
use crate::app::view::ComposerView;

pub(super) const LINK: &str = "https://youtu.be/dQw4w9WgXcQ";
const PLAYLIST: &str = "https://www.youtube.com/playlist?list=PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf";

/// In the room, the chat "discussion" on screen.
pub(super) fn chatting(role: Role) -> Rig {
    let mut rig = Rig::new(role);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    rig
}

pub(super) fn composer(rig: &Rig) -> ComposerView {
    let view = rig.harness.server_view();
    view.chat().cloned().expect("displayed chat").composer
}

pub(super) fn draft(rig: &Rig) -> String {
    composer(rig).draft.text
}

pub(super) fn typed(rig: &mut Rig, text: &str) {
    rig.intent(Intent::Edit(Field::Composer, text.to_owned()));
}

/// Types `text` then Enter, the list closed if any: what leaves.
pub(super) fn enter(rig: &mut Rig, text: &str) -> Vec<Command> {
    typed(rig, text);
    let sends =
        |command: &Command| matches!(command, Command::Request { .. } | Command::Ask { .. });
    let mut commands = rig.harness.intent(Intent::Submit(Field::Composer));
    commands.retain(sends);
    commands
}

/// The playback request that this command sends; its text is gone.
fn request(rig: &mut Rig, text: &str) -> PlaybackRequest {
    let commands = enter(rig, text);
    let [
        Command::Request {
            message: ClientMessage::Playback(request),
            ..
        }
        | Command::Ask {
            message: ClientMessage::Playback(request),
            ..
        },
    ] = commands.as_slice()
    else {
        panic!(
            "{text}: one request expected, got {commands:?}, {:?}",
            composer(rig).error
        );
    };
    assert_eq!(draft(rig), "", "{text}");
    request.clone()
}

/// What an action on the item 7 sends.
fn action(rig: &mut Rig, text: &str) -> PlaybackAction {
    match request(rig, text) {
        PlaybackRequest::ControlPlayback {
            entry_id: on,
            action,
        } => {
            assert_eq!(on, entry_id(7), "{text}");
            action
        }
        other => panic!("{text}: an action expected, got {other:?}"),
    }
}

/// Nothing leaves, the text stays, and this is said under it.
pub(super) fn refused(rig: &mut Rig, text: &str, why: &str) {
    assert!(enter(rig, text).is_empty(), "{text}");
    assert_eq!(draft(rig), text);
    assert_eq!(composer(rig).error.as_deref(), Some(why), "{text}");
}

/// `text` goes as a message, and nothing else.
fn ordinary(rig: &mut Rig, text: &str) {
    let commands = enter(rig, text);
    let published = matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::SendMessage { .. },
            ..
        }]
    );
    assert!(published, "{text}: {commands:?}");
}

pub(super) fn features(rig: &mut Rig, playback: FeatureState, music: FeatureState) {
    let features = ServerFeatures {
        playback,
        music,
        ..ServerFeatures::default()
    };
    rig.message(ServerMessage::Direct(DirectEvent::ServerFeaturesChanged {
        features,
    }));
}

pub(super) fn queued(rig: &mut Rig, items: &[Item]) {
    for event in queues(SALON, items) {
        rig.told(event);
    }
}

pub(super) fn offered(rig: &Rig) -> Vec<String> {
    let rows = composer(rig).suggestions;
    rows.into_iter().map(|row| row.label).collect()
}

/// F514: each command that acts on what plays, in one request.
#[test]
fn each_command_sends_its_request() {
    let mut rig = chatting(Role::Admin);
    rig.play(7);
    advance(&mut rig.harness, Duration::from_secs(5));
    let at = |seconds: u64| PlaybackPosition::new(seconds * 1000).unwrap();
    for (text, expected) in [
        (
            "!pause",
            PlaybackAction::Pause {
                position_ms: at(65),
            },
        ),
        (
            "!RESUME",
            PlaybackAction::Resume {
                position_ms: at(65),
            },
        ),
        (
            "!seek 1:30",
            PlaybackAction::Seek {
                position_ms: at(90),
            },
        ),
        (
            "!seek +30",
            PlaybackAction::Seek {
                position_ms: at(95),
            },
        ),
        (
            "!seek -10",
            PlaybackAction::Seek {
                position_ms: at(55),
            },
        ),
        ("!seek -500", PlaybackAction::Seek { position_ms: at(0) }),
        ("!skip", PlaybackAction::Skip),
        (
            "!speed 1,5",
            PlaybackAction::SetSpeed {
                speed: PlaybackSpeed::Fast,
            },
        ),
    ] {
        assert_eq!(action(&mut rig, text), expected, "{text}");
    }
    let channel_id = channel(SALON);
    let media = PlaybackMedia::Video;
    assert_eq!(
        request(&mut rig, "!stop"),
        PlaybackRequest::StopPlayback { channel_id, media }
    );
    assert_eq!(
        request(&mut rig, "!queue"),
        PlaybackRequest::FetchPlayback { channel_id }
    );
    let items = [
        item(8, PlaybackMedia::Video, BOB),
        item(9, PlaybackMedia::Video, ME),
    ];
    queued(&mut rig, &items);
    assert_eq!(
        request(&mut rig, "!remove 2"),
        PlaybackRequest::ControlPlayback {
            entry_id: entry_id(9),
            action: PlaybackAction::Remove,
        }
    );
    assert_eq!(
        request(&mut rig, "!clear"),
        PlaybackRequest::ClearPlaybackQueue { channel_id, media }
    );
}

/// F519: `!stop` and `!clear` act on what plays, music or videos, and on
/// nothing of the other.
#[test]
fn stop_and_clear_name_the_kind_that_plays() {
    let mut rig = chatting(Role::Admin);
    let (channel_id, media) = (channel(SALON), PlaybackMedia::Music);
    let music = item(7, media, BOB);
    rig.changed(Some(current(music, PlaybackState::Playing, 0)));
    queued(&mut rig, &[item(8, PlaybackMedia::Video, BOB)]);
    refused(&mut rig, "!clear", "Rien à retirer de la file");
    queued(
        &mut rig,
        &[item(8, PlaybackMedia::Video, BOB), item(9, media, BOB)],
    );
    let clear = PlaybackRequest::ClearPlaybackQueue { channel_id, media };
    assert_eq!(request(&mut rig, "!clear"), clear);
    let stop = PlaybackRequest::StopPlayback { channel_id, media };
    assert_eq!(request(&mut rig, "!stop"), stop);
}

/// F514, F516: a launch names the chat it is written in.
#[test]
fn a_launch_sends_the_video_and_the_chat() {
    let mut rig = chatting(Role::Member);
    let PlaybackRequest::StartPlayback {
        text_channel_id,
        media,
        target,
    } = request(&mut rig, &format!("!watch {LINK}"))
    else {
        panic!("a launch expected");
    };
    assert_eq!(
        (text_channel_id, media),
        (channel(DISCUSSION), PlaybackMedia::Video)
    );
    assert!(
        matches!(target, PlaybackTarget::Video { video_id } if video_id.as_str() == "dQw4w9WgXcQ")
    );
}

/// F546: without the music program, neither music, nor a title, nor a
/// playlist; with it, music and playlists leave.
#[test]
fn what_needs_the_music_program_is_said_unavailable() {
    let unavailable = "Fonctionnalité non disponible sur ce serveur";
    let mut rig = chatting(Role::Member);
    let (play, playlist) = (format!("!play {LINK}"), format!("!watch {PLAYLIST}"));
    for text in [&play, &playlist, "!watch daft punk"] {
        refused(&mut rig, text, unavailable);
    }
    typed(&mut rig, "!");
    assert!(!offered(&rig).contains(&"!play".to_owned()));
    features(&mut rig, FeatureState::Enabled, FeatureState::Enabled);
    assert!(offered(&rig).contains(&"!play".to_owned()));
    for text in [&play, &playlist] {
        assert!(matches!(
            request(&mut rig, text),
            PlaybackRequest::StartPlayback { .. }
        ));
    }
    let title_too = "Ajoutez un titre ou un lien YouTube après !watch";
    refused(&mut rig, "!watch", title_too);
}

/// F514: malformed, a command keeps its text and says what to correct, until
/// the text changes.
#[test]
fn a_malformed_command_stays_with_what_to_correct() {
    let mut rig = chatting(Role::Admin);
    rig.play(7);
    for (text, why) in [
        (
            "!seek demain",
            "Position attendue après !seek : 1:30, 1:02:03, 83, +30 ou -10",
        ),
        ("!skip deux", "!skip s'écrit seul"),
        ("!watch", "Ajoutez un lien YouTube après !watch"),
        (
            "!watch https://vimeo.com/1",
            "Seuls les liens YouTube peuvent être lancés",
        ),
    ] {
        refused(&mut rig, text, why);
    }
    typed(&mut rig, "!watch lien");
    assert_eq!(composer(&rig).error, None);
}

/// F514: an unknown word, a reply, an edit and a message with a file are
/// ordinary messages.
#[test]
fn what_is_not_a_command_goes_as_a_message() {
    let mut rig = chatting(Role::Member);
    rig.play(7);
    ordinary(&mut rig, "!!!");
    ordinary(&mut rig, "!bonjour");
    rig.message(ServerMessage::MessageCreated {
        message: message(40, DISCUSSION, ME),
    });
    rig.intent(Intent::Reply(ReplyIntent::Start(message_id(40))));
    typed(&mut rig, "!");
    assert_eq!(offered(&rig), Vec::<String>::new());
    ordinary(&mut rig, "!skip");
    rig.intent(Intent::StartEdit(message_id(40)));
    typed(&mut rig, "!");
    assert_eq!(offered(&rig), Vec::<String>::new());
    let commands = enter(&mut rig, "!skip");
    assert!(
        matches!(
            commands.as_slice(),
            [Command::Request {
                message: ClientMessage::EditMessage { .. },
                ..
            }]
        ),
        "{commands:?}"
    );
    rig.intent(attach(&["/docs/a.pdf"]));
    typed(&mut rig, "!");
    assert_eq!(offered(&rig), Vec::<String>::new());
    for command in enter(&mut rig, "!skip") {
        let playback = matches!(
            command,
            Command::Request {
                message: ClientMessage::Playback(_),
                ..
            }
        );
        assert!(!playback, "a message with a file is not a command");
    }
}

/// F516, F522, F524: what is not allowed is said, and the text stays.
#[test]
fn a_command_that_is_not_allowed_says_why() {
    let mut rig = chatting(Role::Member);
    refused(
        &mut rig,
        "!pause",
        "Rien n'est lancé dans votre canal vocal",
    );
    rig.play(7);
    let no_control = "Seuls un admin et la personne qui l'a demandé peuvent agir dessus";
    refused(&mut rig, "!pause", no_control);
    refused(&mut rig, "!stop", "Action réservée aux admins");
    refused(&mut rig, "!clear", "Rien à retirer de la file");
    queued(
        &mut rig,
        &[
            item(8, PlaybackMedia::Video, ME),
            item(9, PlaybackMedia::Video, BOB),
        ],
    );
    refused(&mut rig, "!remove 3", "Pas de numéro 3 dans la file");
    refused(&mut rig, "!remove 2", no_control);
    let mine = current(
        item(10, PlaybackMedia::Music, ME),
        PlaybackState::Playing,
        0,
    );
    rig.changed(Some(mine));
    refused(
        &mut rig,
        "!speed 2",
        "La vitesse ne se change que pour une vidéo",
    );
    features(&mut rig, FeatureState::Disabled, FeatureState::Disabled);
    let off = "Fonctionnalité non disponible sur ce serveur";
    refused(&mut rig, &format!("!watch {LINK}"), off);
    rig.message(voice_left(ME, SALON, VoiceLeaveReason::Left));
    rig.intent(Intent::LeaveVoice);
    refused(
        &mut rig,
        "!queue",
        "Rejoignez d'abord un canal vocal de ce serveur",
    );
}
