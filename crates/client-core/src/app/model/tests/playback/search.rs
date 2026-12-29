//! A title searched for from the chat (F517): its results, how one is chosen,
//! and everything that ends the search before.

use disvoice_protocol::{
    ErrorCode, FeatureState, PlaybackDuration, PlaybackFailure, PlaybackResult, PlaybackResults,
    PlaybackTarget, PreviewLabel, RequestId, VoiceLeaveReason,
};

use super::super::alerts::{JEUX, notice, voice_left};
use super::super::attach::attach;
use super::super::{ANNONCES, DISCUSSION, message, message_id};
use super::commands::{chatting, composer, draft, enter, features, typed};
use super::*;
use crate::app::command::Asked;
use crate::app::intent::{Field, ReplyIntent};
use crate::app::view::{LookupView, ResultView};
use crate::servers::RequestError;

/// Drawn as it is: neither bold, nor a mention, nor a link.
const TITLE: &str = "**Around** the @bob https://exemple.fr";

/// In the room and in the chat, the music program there.
fn ready() -> Rig {
    let mut rig = chatting(Role::Member);
    features(&mut rig, FeatureState::Enabled, FeatureState::Enabled);
    rig
}

fn result(rank: u64) -> PlaybackResult {
    PlaybackResult {
        video_id: VideoId::new(format!("dQw4w9WgXc{rank}")).unwrap(),
        title: PreviewTitle::new(format!("{TITLE} {rank}")).unwrap(),
        channel: PreviewLabel::new("_Daft_ Punk").unwrap(),
        duration_ms: PlaybackDuration::new(3_723_000 + rank * 1000).unwrap(),
    }
}

/// Writes the command: the title that leaves, and its ticket.
fn searched(rig: &mut Rig, text: &str) -> (String, u64) {
    let commands = enter(rig, text);
    let [
        Command::Ask {
            message: ClientMessage::Playback(PlaybackRequest::SearchPlayback { text }),
            asked: Asked::Search(ticket),
            ..
        },
    ] = commands.as_slice()
    else {
        panic!("a search expected, got {commands:?}");
    };
    (text.to_string(), *ticket)
}

fn answered(rig: &mut Rig, ticket: u64, answer: Result<PlaybackEvent, RequestError>) {
    let answer = (Asked::Search(ticket), answer.map(ServerMessage::Playback));
    let commands = rig
        .harness
        .model
        .reply_arrived(A, answer, &rig.harness.states);
    rig.carry_out(commands);
}

fn found(rig: &mut Rig, ticket: u64, count: u64) {
    let results = PlaybackResults::new((0..count).map(result).collect()).unwrap();
    let request_id = RequestId(1);
    let event = PlaybackEvent::PlaybackSearchResults {
        request_id,
        results,
    };
    answered(rig, ticket, Ok(event));
}

/// Five results on screen; the ticket of the search.
fn five(rig: &mut Rig, text: &str) -> u64 {
    let (_, ticket) = searched(rig, text);
    found(rig, ticket, 5);
    assert_eq!(results(rig).len(), 5);
    ticket
}

fn lookup(rig: &Rig) -> Option<LookupView> {
    composer(rig).lookup
}

fn results(rig: &Rig) -> Vec<ResultView> {
    lookup(rig).map(|shown| shown.results).unwrap_or_default()
}

fn selected(rig: &Rig) -> Option<usize> {
    results(rig).iter().position(|result| result.selected)
}

/// The launch among `commands`: what plays, and which result it is.
fn launch(commands: &[Command]) -> Option<(PlaybackMedia, String)> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            message:
                ClientMessage::Playback(PlaybackRequest::StartPlayback {
                    text_channel_id,
                    media,
                    target: PlaybackTarget::Video { video_id },
                }),
            asked: Asked::Launch(_),
            ..
        } => {
            assert_eq!(*text_channel_id, channel(DISCUSSION));
            Some((*media, video_id.as_str().to_owned()))
        }
        _ => None,
    })
}

fn press_enter(rig: &mut Rig) -> Vec<Command> {
    rig.harness.intent(Intent::Submit(Field::Composer))
}

/// F514, F517: a title is searched for, for music as for a video, and its text
/// is gone; the wait is said, then the five results, as YouTube wrote them.
#[test]
fn a_title_shows_its_five_results() {
    for text in ["!play daft  punk", "!watch daft  punk"] {
        let mut rig = ready();
        let (title, ticket) = searched(&mut rig, text);
        assert_eq!((title.as_str(), draft(&rig).as_str()), ("daft  punk", ""));
        let waiting = lookup(&rig).expect("the wait");
        assert_eq!(waiting.text, "Recherche de « daft  punk »…");
        assert!(waiting.results.is_empty() && !waiting.takes_keys);
        assert!(waiting.close.is_some());
        found(&mut rig, ticket, 5);
        assert_eq!(lookup(&rig).unwrap().text, "Résultats pour « daft  punk »");
        let shown = results(&rig);
        assert_eq!(shown.len(), 5);
        assert_eq!(shown[1].title, format!("{TITLE} 1"));
        assert_eq!(shown[1].details, "_Daft_ Punk \u{b7} 1:02:04");
        assert_eq!(notice(&rig.harness), None);
    }
}

/// F517: a click, or the arrows and Enter, launch the one chosen, for what the
/// command asked; the list gives way to the launch on its way.
#[test]
fn the_chosen_result_is_launched() {
    let mut rig = ready();
    five(&mut rig, "!play daft punk");
    let click = results(&rig)[3].intent.clone();
    let commands = rig.harness.intent(click.clone());
    let music = (PlaybackMedia::Music, "dQw4w9WgXc3".to_owned());
    assert_eq!(launch(&commands), Some(music));
    let waiting = lookup(&rig).expect("the launch");
    assert_eq!(waiting.text, "Lancement en cours…");
    assert!(waiting.results.is_empty() && waiting.close.is_none());
    // The second half of a double click.
    assert_eq!(launch(&rig.harness.intent(click)), None);

    let mut rig = ready();
    five(&mut rig, "!watch daft punk");
    assert_eq!(selected(&rig), Some(0));
    assert!(composer(&rig).arrows_choose());
    for (arrow, expected) in [
        (Intent::ArrowUp as fn(Field) -> Intent, 4),
        (Intent::ArrowDown, 0),
        (Intent::ArrowDown, 1),
        (Intent::ArrowDown, 2),
        (Intent::ArrowUp, 1),
    ] {
        rig.intent(arrow(Field::Composer));
        assert_eq!(selected(&rig), Some(expected));
    }
    let video = (PlaybackMedia::Video, "dQw4w9WgXc1".to_owned());
    assert_eq!(launch(&press_enter(&mut rig)), Some(video));
    assert!(results(&rig).is_empty());
}

/// F519: the wait of a launch is shown until its answer.
#[test]
fn a_launch_is_shown_until_its_answer() {
    let mut rig = ready();
    let commands = enter(&mut rig, "!watch https://youtu.be/dQw4w9WgXcQ");
    let [
        Command::Ask {
            asked: asked @ Asked::Launch(_),
            ..
        },
    ] = commands.as_slice()
    else {
        panic!("a launch expected, got {commands:?}");
    };
    assert_eq!(lookup(&rig).unwrap().text, "Lancement en cours…");
    rig.intent(Intent::SelectChannel(channel(SALON)));
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(lookup(&rig).is_some());
    let answer = (*asked, Err(RequestError::Interrupted));
    let model = &mut rig.harness.model;
    model.reply_arrived(A, answer, &rig.harness.states);
    assert_eq!(lookup(&rig), None);
}

/// An answer that is late says nothing: the search it answers was replaced.
#[test]
fn a_superseded_answer_is_dropped() {
    let mut rig = ready();
    let (_, first) = searched(&mut rig, "!play premier");
    let (_, second) = searched(&mut rig, "!play second");
    found(&mut rig, first, 3);
    assert!(results(&rig).is_empty());
    assert_eq!(lookup(&rig).unwrap().text, "Recherche de « second »…");
    found(&mut rig, second, 2);
    assert_eq!(results(&rig).len(), 2);
    let old = PlaybackIntent::PickResult(first, 0);
    assert_eq!(launch(&rig.harness.intent(Intent::Playback(old))), None);
    let failed = PlaybackEvent::PlaybackFailed {
        request_id: RequestId(1),
        reason: PlaybackFailure::RateLimited,
    };
    answered(&mut rig, first, Ok(failed));
    assert_eq!((results(&rig).len(), notice(&rig.harness)), (2, None));
}

/// Another chat on screen: the search is over, its answer says nothing, and
/// nothing is there on the way back.
#[test]
fn another_chat_ends_the_search() {
    let mut rig = ready();
    let (_, ticket) = searched(&mut rig, "!play daft punk");
    rig.intent(Intent::SelectChannel(channel(ANNONCES)));
    found(&mut rig, ticket, 5);
    assert_eq!((lookup(&rig), notice(&rig.harness)), (None, None));
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(lookup(&rig), None);

    let ticket = five(&mut rig, "!play daft punk");
    rig.intent(Intent::SelectChannel(channel(ANNONCES)));
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(lookup(&rig), None);
    let old = PlaybackIntent::PickResult(ticket, 0);
    assert_eq!(launch(&rig.harness.intent(Intent::Playback(old))), None);
}

/// Another voice channel, or none: the search was for the one before.
#[test]
fn another_voice_channel_ends_the_search() {
    for (to, waiting) in [(None, true), (None, false), (Some(JEUX), false)] {
        let mut rig = ready();
        let (_, ticket) = searched(&mut rig, "!play daft punk");
        if !waiting {
            found(&mut rig, ticket, 5);
        }
        rig.harness.states.voice = to.map(|room| (A, channel(room)));
        rig.message(voice_left(ME, SALON, VoiceLeaveReason::Left));
        assert_eq!(lookup(&rig), None, "{to:?}");
        found(&mut rig, ticket, 5);
        assert_eq!((lookup(&rig), notice(&rig.harness)), (None, None));
    }
}

/// Escape and "Close" give up the search, awaited or answered, before the
/// reply; the text does not come back.
#[test]
fn escape_gives_up_the_search() {
    for close in [
        Intent::Cancel,
        Intent::Playback(PlaybackIntent::CloseSearch),
    ] {
        let mut rig = ready();
        let (_, ticket) = searched(&mut rig, "!play daft punk");
        rig.intent(close.clone());
        assert_eq!(lookup(&rig), None);
        found(&mut rig, ticket, 5);
        assert_eq!((lookup(&rig), notice(&rig.harness)), (None, None));
        five(&mut rig, "!play daft punk");
        rig.intent(close);
        assert_eq!((lookup(&rig), draft(&rig).as_str()), (None, ""));
    }
    let mut rig = ready();
    rig.message(ServerMessage::MessageCreated {
        message: message(40, DISCUSSION, ME),
    });
    five(&mut rig, "!play daft punk");
    rig.intent(Intent::Reply(ReplyIntent::Start(message_id(40))));
    rig.intent(Intent::Cancel);
    assert_eq!(lookup(&rig), None);
    assert!(composer(&rig).reply.is_some());
    rig.intent(Intent::Cancel);
    assert!(composer(&rig).reply.is_none());
}

/// X25: the text comes back only if the search never left; the reason is said
/// each time.
#[test]
fn a_search_that_never_left_gives_its_text_back() {
    let failed = |reason| PlaybackEvent::PlaybackFailed {
        request_id: RequestId(1),
        reason,
    };
    let retry_in_ms = disvoice_protocol::RetryDelay::new(30 * 60_000).unwrap();
    for (answer, kept, said) in [
        (
            Err(RequestError::NotConnected),
            "!play daft punk",
            "Lancement impossible",
        ),
        (Err(RequestError::Interrupted), "", "Lancement impossible"),
        (
            Err(RequestError::Rejected(ErrorCode::Forbidden)),
            "",
            "Le droit de ce canal vocal",
        ),
        (
            Ok(failed(PlaybackFailure::MusicNotInstalled)),
            "",
            "Fonctionnalité",
        ),
        // F564: like a link.
        (
            Ok(failed(PlaybackFailure::YoutubeRefuses { retry_in_ms })),
            "",
            "YouTube refuse les demandes pour le moment. Réessayez dans 30 minutes.",
        ),
    ] {
        let mut rig = ready();
        let (_, ticket) = searched(&mut rig, "!play daft punk");
        answered(&mut rig, ticket, answer);
        assert_eq!((lookup(&rig), draft(&rig).as_str()), (None, kept));
        let shown = notice(&rig.harness).expect("a reason");
        assert!(shown.starts_with(said), "{shown}");
    }
}

/// The launch of a result that never left gives back the command it came from.
#[test]
fn a_chosen_result_that_never_left_gives_the_command_back() {
    let mut rig = ready();
    five(&mut rig, "!play daft punk");
    let commands = press_enter(&mut rig);
    let asked = commands.iter().find_map(|command| match command {
        Command::Ask { asked, .. } => Some(*asked),
        _ => None,
    });
    let answer = (asked.expect("a launch"), Err(RequestError::NotConnected));
    let model = &mut rig.harness.model;
    model.reply_arrived(A, answer, &rig.harness.states);
    assert_eq!(draft(&rig), "!play daft punk");
}

#[test]
fn a_title_without_result_says_so() {
    let mut rig = ready();
    let (_, ticket) = searched(&mut rig, "!play zzzz");
    found(&mut rig, ticket, 0);
    assert_eq!((lookup(&rig), draft(&rig).as_str()), (None, ""));
    let said = notice(&rig.harness);
    assert_eq!(said.as_deref(), Some("Aucun résultat pour « zzzz »"));
}

/// Something is written or attached: Enter sends it, and launches nothing; a
/// click still chooses.
#[test]
fn enter_sends_what_is_written_first() {
    let mut rig = ready();
    five(&mut rig, "!play daft punk");
    typed(&mut rig, "bonjour");
    assert_eq!(selected(&rig), None);
    assert!(!composer(&rig).arrows_choose());
    let commands = enter(&mut rig, "bonjour");
    assert!(
        matches!(
            commands.as_slice(),
            [Command::Request {
                message: ClientMessage::SendMessage { .. },
                ..
            }]
        ),
        "{commands:?}"
    );
    assert_eq!(selected(&rig), Some(0));
    rig.intent(attach(&["/docs/a.pdf"]));
    assert_eq!(selected(&rig), None);
    assert_eq!(launch(&press_enter(&mut rig)), None);
    let click = results(&rig)[2].intent.clone();
    assert!(launch(&rig.harness.intent(click)).is_some());
}

/// What the search needed is gone when a result is chosen: it is said, and the
/// list stays.
#[test]
fn a_result_is_checked_again_when_it_is_chosen() {
    let mut rig = ready();
    five(&mut rig, "!play daft punk");
    features(&mut rig, FeatureState::Enabled, FeatureState::Disabled);
    assert_eq!(launch(&press_enter(&mut rig)), None);
    let said = notice(&rig.harness);
    let unavailable = "Fonctionnalité non disponible sur ce serveur";
    assert_eq!(said.as_deref(), Some(unavailable));
    assert_eq!(results(&rig).len(), 5);
}
