//! Notes left in the chat by the music and the videos, against a real
//! server (F539, F540): what their readers receive, never unread, found by
//! their title, never edited, deleted by the person who launched or an
//! admin, quoted then gone, without link preview.

mod common;
mod direct_common;
mod files_common;
mod note_common;
mod play_common;
mod preview_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod youtube_common;

use std::time::Duration;

use direct_common::mark_read;
use disvoice_protocol::{
    ChatMessage, ClientMessage, ErrorCode, MessageContent, PlaybackDuration, PlaybackOutcome,
    PlaybackReport, QuotedContent, Reply, Role, ServerMessage,
};
use note_common::Wrote::{Corrected, Left};
use note_common::{
    Bench, delete, is_note, next_wrote, note, reply, search, skip, unread, video_id,
};
use play_common::{at, report, watch};
use preview_common::received;
use profile_common::fetch_profile;
use storage_common::{history, pin};
use youtube_common::oembed_path;

/// F539, F536: signed by the person who launched, data only; neither a
/// sentence nor the voice channel. Refused later, the same message says why, as
/// if it always had: no mark of an edit.
#[tokio::test]
async fn a_note_holds_data_only() {
    let mut bench = Bench::start().await;
    let (alice, general) = (bench.alice.user_id, bench.general);
    let played = PlaybackReport::Playing {
        duration_ms: PlaybackDuration::new(600_000).unwrap(),
        position_ms: at(0),
    };
    for (said, corrected) in [
        (played, None),
        (PlaybackReport::Blocked, Some(PlaybackOutcome::Blocked)),
        (PlaybackReport::Live, Some(PlaybackOutcome::Live)),
    ] {
        let entry = bench.launch(general, "Un titre").await;
        let (wrote, left) = next_wrote(&mut bench.bob).await;
        assert_eq!(wrote, Left("Un titre".into(), PlaybackOutcome::Launched));
        assert_eq!(left.content, MessageContent::Playback(note("Un titre")));
        assert_eq!((left.author_id, left.channel_id), (alice, general));
        assert_eq!(left.author_nickname.as_str(), "alice");
        assert_eq!((&left.link_preview, &left.reply), (&None, &None));
        assert_eq!(left.edited_at, None);
        let frame = serde_json::to_string(&left).unwrap();
        for absent in ["salon-vocal", "body", "attachments"] {
            assert!(!frame.contains(absent), "{absent} in {frame}");
        }

        watch(&mut bench.alice, entry).await.unwrap();
        report(&mut bench.alice, entry, said).await.unwrap();
        skip(&mut bench.alice, entry).await;
        let Some(outcome) = corrected else { continue };
        let (wrote, now) = next_wrote(&mut bench.bob).await;
        assert_eq!(wrote, Corrected("Un titre".into(), outcome));
        let content = now.content.clone();
        assert_eq!(ChatMessage { content, ..left }, now, "nothing else changes");
        assert_eq!(history(&mut bench.bob, general).await[0], now);
    }
    bench.previews.server.shutdown().await;
}

/// F540: nobody finds a note unread when they come back, nor in the state
/// sent after a change of role; read or not, it hides no real message.
#[tokio::test]
async fn a_note_is_never_unread_after_a_reconnection() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    bench.note_of_alice("@bob, @tous").await;
    assert_eq!(bench.unread_of_bob().await, []);

    // A note among real messages, then last of the channel.
    let first = bench.alice.send(general, Some("un"), &[]).await.unwrap();
    let middle = bench.note_of_alice("au milieu").await;
    bench.alice.send(general, Some("deux"), &[]).await.unwrap();
    let last = bench.note_of_alice("en dernier").await;
    assert_eq!(bench.unread_of_bob().await, [unread(general, 2, 0)]);
    for (read, expected) in [
        (first.id, vec![unread(general, 1, 0)]),
        (middle.id, vec![unread(general, 1, 0)]),
        (last.id, vec![]),
    ] {
        mark_read(&mut bench.bob, general, read).await.unwrap();
        assert_eq!(bench.unread_of_bob().await, expected);
    }
    bench.note_of_alice("après la lecture").await;
    assert_eq!(bench.unread_of_bob().await, []);
    bench.alice.send(general, Some("trois"), &[]).await.unwrap();
    assert_eq!(bench.unread_of_bob().await, [unread(general, 1, 0)]);

    let promotion = ClientMessage::SetRole {
        user_id: bench.bob.user_id,
        role: Role::Admin,
    };
    bench.admin.ask(promotion).await.0.unwrap();
    let refreshed = bench
        .bob
        .wait_for(|m| matches!(m, ServerMessage::ViewRefreshed { .. }))
        .await;
    let ServerMessage::ViewRefreshed { server } = refreshed else {
        unreachable!()
    };
    assert_eq!(server.unread, [unread(general, 1, 0)]);
    bench.previews.server.shutdown().await;
}

/// F540: read in the history and the pins and found by its title, also after
/// a restart; it is not a message its author wrote (F307).
#[tokio::test]
async fn a_note_is_read_and_found_like_a_message() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    let left = bench.note_of_alice("Été à la plage").await;
    pin(&mut bench.admin, left.id).await;
    assert_eq!(search(&mut bench.bob, "plage ete").await[0].id, left.id);
    assert!(search(&mut bench.bob, "dQw4w9WgXcQ").await.is_empty());

    bench.previews = bench.previews.restart().await;
    bench.unread_of_bob().await;
    let page = history(&mut bench.bob, general).await;
    assert_eq!(page.len(), 1);
    assert_eq!((page[0].id, &page[0].content), (left.id, &left.content));
    let found = search(&mut bench.bob, "plage").await;
    assert_eq!(found, page, "same message, pinned");
    let alice = fetch_profile(&mut bench.bob, bench.alice.user_id).await;
    assert_eq!(alice.unwrap().message_count.get(), 0);
    bench.previews.server.shutdown().await;
}

/// F540: its author cannot edit it, nobody else either; only its author or
/// an admin deletes it.
#[tokio::test]
async fn a_note_is_deleted_but_never_edited() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    let own = bench.note_of_alice("Un titre").await;
    let moderated = bench.note_of_alice("Un autre titre").await;
    for (session, code) in [
        (&mut bench.alice, ErrorCode::InvalidState),
        (&mut bench.bob, ErrorCode::Forbidden),
        (&mut bench.admin, ErrorCode::Forbidden),
    ] {
        let refused = session.edit(own.id, Some("https://exemple.fr"), &[]).await;
        assert_eq!(refused, Err(code));
    }
    let page = history(&mut bench.alice, general).await;
    assert_eq!(page, [moderated.clone(), own.clone()], "nothing changed");

    let refused = delete(&mut bench.bob, own.id).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    delete(&mut bench.alice, own.id).await.unwrap();
    delete(&mut bench.admin, moderated.id).await.unwrap();
    for id in [own.id, moderated.id] {
        let deleted = bench
            .bob
            .wait_for(|m| matches!(m, ServerMessage::MessageDeleted { .. }))
            .await;
        assert!(
            matches!(deleted, ServerMessage::MessageDeleted { message_id, .. } if message_id == id)
        );
    }
    assert_eq!(history(&mut bench.bob, general).await, []);
    assert!(search(&mut bench.bob, "titre").await.is_empty());
    bench.previews.server.shutdown().await;
}

/// F211, F539: an answer quotes the note whole and warns its author like any
/// answer; the note deleted, it quotes nothing.
#[tokio::test]
async fn a_reply_quotes_a_note_until_it_is_deleted() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    let left = bench.note_of_alice("Un titre").await;
    let answer = reply(&mut bench.bob, &left, "super").await;
    let Some(Reply::Available {
        message_id,
        author_id,
        content,
        ..
    }) = answer.reply
    else {
        panic!("quoted note expected")
    };
    assert_eq!((message_id, author_id), (left.id, bench.alice.user_id));
    assert_eq!(content, QuotedContent::Playback(note("Un titre")));
    let address = bench.previews.server.local_addr();
    let alice = files_common::Session::open(address, &bench.alice_client, "alice").await;
    assert_eq!(alice.server.unread, [unread(general, 1, 1)]);

    delete(&mut bench.admin, left.id).await.unwrap();
    let page = history(&mut bench.bob, general).await;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].reply, Some(Reply::Unavailable));
    bench.previews.server.shutdown().await;
}

/// F539: a link in a title loads no preview, at the note or after a refused
/// edit.
#[tokio::test]
async fn a_note_never_asks_a_link_preview() {
    let mut bench = Bench::start().await;
    bench.previews.site("exemple.fr");
    let left = bench.note_of_alice("Voir https://exemple.fr/page").await;
    let refused = bench.alice.edit(left.id, Some("https://exemple.fr"), &[]);
    assert_eq!(refused.await, Err(ErrorCode::InvalidState));
    let seen = received(&mut bench.bob, Duration::from_millis(500)).await;
    assert_eq!(seen.iter().filter(|m| is_note(m)).count(), 1);
    assert!(
        !seen
            .iter()
            .any(|m| matches!(m, ServerMessage::LinkPreview(_)))
    );
    // The title of the video, asked by its launch, and nothing else.
    assert_eq!(bench.previews.paths(), [oembed_path(&video_id())]);
    assert_eq!(history(&mut bench.bob, bench.general).await, [left]);
    bench.previews.server.shutdown().await;
}
