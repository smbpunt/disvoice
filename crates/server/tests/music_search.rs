//! Searches through the music program (F517, F519, F547): what it is told,
//! what the requester gets, the rate, and a program that answers late, badly,
//! or not at all.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use disvoice_protocol::PlaybackFailure::{self, MusicUnavailable, RateLimited, YoutubeUnavailable};
use disvoice_protocol::companion::{CompanionFailure, FoundVideos, FromCompanion};
use disvoice_protocol::{CompanionState, RequestId, ServerMessage};
use music_common::{
    Program, accepted, connected, failed, found, key, lasts, listed, pass, queued, results, search,
    text,
};
use play_common::{Bench, playback_events};
use playback_common::{ON, next_status};
use tokio_tungstenite::tungstenite::Message;

/// F517: at most five results, cleaned, for the only session that asked; the
/// program is told the title, and nothing of who asks nor from where.
#[tokio::test]
async fn the_results_go_to_the_session_that_asked() {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let id = accepted(&mut alice, search("une chanson")).await;
    let sent = program.next_text().await.unwrap();
    assert_eq!(
        sent,
        r#"{"type":"search","request_id":1,"text":"une chanson"}"#
    );
    let results_sent = FoundVideos::new(vec![
        found("aaaaaaaaaaa", "<b>Une</b> \u{202e}chanson", 60),
        found("bbbbbbbbbbb", "Un concert", 7 * 3600),
    ]);
    let answer = FromCompanion::Found {
        request_id: RequestId(1),
        results: results_sent.unwrap(),
    };
    program.send(&answer).await;
    // Said twice: the second is an answer to nothing.
    program.send(&answer).await;
    let results = results(&mut alice, id).await.unwrap();
    let shown: Vec<_> = results
        .iter()
        .map(|one| (one.video_id.as_str(), one.title.as_str(), one.duration_ms))
        .collect();
    let expected = [
        ("aaaaaaaaaaa", "<b>Une</b> chanson", lasts(60)),
        ("bbbbbbbbbbb", "Un concert", lasts(7 * 3600)),
    ];
    assert_eq!(shown, expected);
    assert_eq!(results[0].channel.as_str(), "Une chaîne");
    let told = bench.told(&mut bob).await;
    let events = playback_events(&told);
    assert!(
        !events.iter().any(|event| answers_a_search(event)),
        "{events:?}"
    );
    let told = bench.told(&mut alice).await;
    let twice = playback_events(&told);
    assert!(
        !twice.iter().any(|event| answers_a_search(event)),
        "{twice:?}"
    );
    bench.server.shutdown().await;
}

fn answers_a_search(event: &disvoice_protocol::PlaybackEvent) -> bool {
    use disvoice_protocol::PlaybackEvent::{PlaybackFailed, PlaybackSearchResults};
    matches!(event, PlaybackSearchResults { .. } | PlaybackFailed { .. })
}

/// F519: ten searches a minute for a member, all their sessions together,
/// apart from their launches; the eleventh reaches no program.
#[tokio::test]
async fn the_eleventh_search_of_the_minute_waits() {
    let (bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for rank in 0..10 {
        let id = accepted(&mut alice, search("une chanson")).await;
        if rank == 0 {
            // A failed one counts too.
            let (number, _) = program.asked_search().await;
            let nothing = failed(number, CompanionFailure::NotFound);
            program.send(&nothing).await;
            let got = results(&mut alice, id).await;
            assert_eq!(got, Err(PlaybackFailure::NotFound));
            bench.clock.advance_seconds(1);
        } else {
            program.find(Vec::new()).await;
            assert_eq!(results(&mut alice, id).await, Ok(Vec::new()));
        }
    }
    let id = accepted(&mut alice, search("une chanson")).await;
    assert_eq!(results(&mut alice, id).await, Err(RateLimited));
    assert!(program.idle().await);
    let music = music_common::music(bench.channel("général"), "aaaaaaaaaaa");
    let id = accepted(&mut alice, music).await;
    program.describe("Une chanson", 60).await;
    assert_eq!(queued(&mut alice, id).await, Ok((0, 1, 1)));
    // A minute after the first one.
    bench.clock.advance_seconds(59);
    let id = accepted(&mut alice, search("une chanson")).await;
    program.find(Vec::new()).await;
    assert_eq!(results(&mut alice, id).await, Ok(Vec::new()));
    bench.server.shutdown().await;
}

/// F547: a program that gives no answer is given up a little after its own
/// limit; one that leaves ends what it was asked.
#[tokio::test]
async fn a_search_without_an_answer_ends() {
    let (mut bench, mut program) = connected().await;
    let mut alice = bench.member("alice").await;
    let id = accepted(&mut alice, search("une chanson")).await;
    let (number, _) = program.asked_search().await;
    pass(&mut bench, &mut program, 64).await;
    let told = bench.told(&mut alice).await;
    assert_eq!(playback_events(&told).len(), 0, "{told:?}");
    pass(&mut bench, &mut program, 1).await;
    assert_eq!(results(&mut alice, id).await, Err(YoutubeUnavailable));
    // Too late, and harmless.
    let late = failed(number, CompanionFailure::Live);
    program.send(&late).await;

    let id = accepted(&mut alice, search("une chanson")).await;
    program.asked_search().await;
    drop(program);
    assert_eq!(results(&mut alice, id).await, Err(MusicUnavailable));
    bench.server.shutdown().await;
}

/// F547: an answer nobody asked for, or to another question, changes nothing
/// for the others and leaves the program there.
#[tokio::test]
async fn an_answer_to_nothing_is_ignored() {
    let (bench, mut program) = connected().await;
    let mut alice = bench.member("alice").await;
    let first = accepted(&mut alice, search("une chanson")).await;
    let (number, _) = program.asked_search().await;
    let second = accepted(&mut alice, search("une autre")).await;
    let RequestId(asked) = program.asked_search().await.0;
    program
        .send(&failed(RequestId(asked + 1), CompanionFailure::Live))
        .await;
    program
        .send(&FromCompanion::Listed {
            request_id: number,
            title: None,
            videos: listed(&[Some(60)]),
            total: 1,
            last: true,
        })
        .await;
    assert_eq!(results(&mut alice, first).await, Err(MusicUnavailable));
    program
        .send(&FromCompanion::Found {
            request_id: RequestId(asked),
            results: FoundVideos::new(vec![found("aaaaaaaaaaa", "Une autre", 60)]).unwrap(),
        })
        .await;
    assert_eq!(results(&mut alice, second).await.unwrap().len(), 1);
    bench.server.shutdown().await;
}

/// F547: too many results, a duration out of bounds, an empty title, a message
/// that does not exist: the program is not that of this server, and leaves
/// with its requests.
#[tokio::test]
async fn an_answer_out_of_bounds_ends_the_connection() {
    let (mut bench, program) = connected().await;
    next_status(&mut bench.root).await;
    let mut alice = bench.member("alice").await;
    let one = |title: &str, ms: u64| {
        format!(
            r#"{{"video_id":"aaaaaaaaaaa","title":"{title}","channel":"C","duration_ms":{ms}}}"#
        )
    };
    let twelve_hours = 12 * 3600 * 1000;
    let mut program = Some(program);
    for results_sent in [
        vec![one("Un titre", 60_000); 6].join(","),
        one("Un titre", twelve_hours + 1),
        one("Un titre", 0),
        one(" ", 60_000),
        one(&"a".repeat(1_001), 60_000),
        one("Un titre", 60_000).replace("aaaaaaaaaaa", "../aaaaaaaa"),
        "{".to_owned(),
    ] {
        // Under the rate of a member and that of the program.
        bench.clock.advance_seconds(7);
        let mut connected = match program.take() {
            Some(program) => program,
            None => reconnect(&mut bench).await,
        };
        let id = accepted(&mut alice, search("une chanson")).await;
        let (RequestId(number), _) = connected.asked_search().await;
        let answer =
            format!(r#"{{"type":"found","request_id":{number},"results":[{results_sent}]}}"#);
        connected.send_raw(Message::text(answer)).await;
        connected.closed().await;
        let got = results(&mut alice, id).await;
        assert_eq!(got, Err(MusicUnavailable), "{results_sent:.80}");
        let absent = (ON, CompanionState::Absent);
        assert_eq!(next_status(&mut bench.root).await, absent);
    }
    bench.server.shutdown().await;
}

async fn reconnect(bench: &mut Bench) -> Program {
    let program = Program::connect(bench.server.local_addr(), &key()).await;
    next_status(&mut bench.root).await;
    program
}

/// F547: a program that floods the server slows only itself down.
#[tokio::test]
async fn a_program_that_floods_bothers_nobody() {
    let (mut bench, mut program) = connected().await;
    let mut alice = bench.member("alice").await;
    for number in 0..200 {
        let unasked = FromCompanion::Described {
            request_id: RequestId(1_000 + number),
            title: text("Un titre"),
            duration_ms: lasts(60),
        };
        program.send(&unasked).await;
    }
    let told = bench.told(&mut alice).await;
    let only_users = |message: &ServerMessage| !matches!(message, ServerMessage::Playback(_));
    assert!(told.iter().all(only_users), "{told:?}");
    bench.server.shutdown().await;
}
