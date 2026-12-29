//! The message of what plays (F539, F543, F563), against a real server: its
//! number, told with the video to those who see the voice channel only; its
//! deletion before a refusal; the only one of a playlist.

mod common;
mod files_common;
mod music_common;
mod note_common;
mod play_common;
mod preview_common;
mod raw_common;
mod storage_common;
mod youtube_common;

use common::Client;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ChatMessage, ClientMessage, MessageContent, MessageId,
    PlaybackAction, PlaybackCount, PlaybackEvent, PlaybackMedia, PlaybackNote, PlaybackOutcome,
    PlaybackReport, PlaylistId, PlaylistNote, PreviewTitle, Role, ServerMessage, ServerSnapshot,
};
use files_common::Session;
use note_common::Wrote::Left;
use note_common::{delete, is_note, next_note, next_wrote, search, skip};
use play_common::{Bench, control, join, playback_events, report, watch};
use storage_common::{history, pin};

fn launched(title: &str) -> note_common::Wrote {
    Left(title.to_owned(), PlaybackOutcome::Launched)
}

async fn promote(bench: &mut Bench, member: &Session) {
    let request = ClientMessage::SetRole {
        user_id: member.user_id,
        role: Role::Admin,
    };
    bench.root.ask(request).await.0.unwrap();
}

async fn reserve(bench: &mut Bench, channel_id: ChannelId) {
    let audience = ChannelAudience::Admins;
    let request = ClientMessage::SetChannelAudience {
        channel_id,
        audience,
    };
    bench.root.ask(request).await.0.unwrap();
}

/// Number of the message told with the only thing that plays.
fn numbered(state: &ServerSnapshot) -> Option<MessageId> {
    let [playing] = &state.playbacks[..] else {
        panic!("one playback expected: {:?}", state.playbacks)
    };
    playing.current.note
}

/// The pinned messages of a channel.
async fn pinned(session: &mut Session, channel_id: ChannelId) -> Vec<ChatMessage> {
    let request = ClientMessage::FetchPins {
        channel_id,
        before: None,
    };
    let is_pins = |message: &ServerMessage| matches!(message, ServerMessage::Pins { .. });
    let (_, mut before) = session.ask(request).await;
    before.retain(is_pins);
    let page = match before.pop() {
        Some(page) => page,
        None => session.wait_for(is_pins).await,
    };
    let ServerMessage::Pins { messages, .. } = page else {
        unreachable!()
    };
    messages
}

/// F539: the same video launched twice has two messages, and the number told is
/// that of the one that plays, live and after a reconnection; the same message
/// is read in the history, in the pins and by the search.
#[tokio::test]
async fn the_same_video_twice_has_two_messages() {
    let mut note_bench = note_common::Bench::start().await;
    let general = note_bench.general;
    let first = note_bench.launch(general, "Un titre").await;
    let one = next_note(&mut note_bench.admin).await;
    // The same video and the same title.
    let request = play_common::video(
        general,
        disvoice_protocol::PlaybackTarget::Video {
            video_id: note_common::video_id(),
        },
    );
    let again = play_common::launch(&mut note_bench.alice, request).await.0;
    assert_eq!(again, Ok(1));
    note_bench.unread_of_bob().await;
    let bob = &mut note_bench.bob;
    assert_eq!(numbered(&bob.server), Some(one.id));

    skip(&mut note_bench.alice, first).await;
    let two = next_note(&mut note_bench.admin).await;
    assert_ne!(one.id, two.id);
    assert_eq!(one.content, two.content);
    let told = |message: &ServerMessage| match message {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            current: Some(current),
            ..
        }) => current.note,
        _ => None,
    };
    let number = bob.wait_for(|message| told(message).is_some()).await;
    assert_eq!(told(&number), Some(two.id));
    note_bench.unread_of_bob().await;
    let bob = &mut note_bench.bob;
    assert_eq!(numbered(&bob.server), Some(two.id));
    assert_eq!(bob.server.unread, []);
    pin(&mut note_bench.admin, two.id).await;
    let ids = |messages: Vec<ChatMessage>| {
        let ids = messages.into_iter().map(|message| message.id);
        ids.collect::<Vec<_>>()
    };
    assert_eq!(ids(history(bob, general).await), [two.id, one.id]);
    assert_eq!(ids(search(bob, "titre").await), [two.id, one.id]);
    assert_eq!(ids(pinned(bob, general).await), [two.id]);
    note_bench.previews.server.shutdown().await;
}

/// F539: deleted before the refusal, a message is not written again; deleted
/// while its video plays, it stops nothing.
#[tokio::test]
async fn a_message_deleted_meanwhile_does_not_come_back() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut reader = bench.member("bob").await;
    let mut alice = bench.seated("alice", salon).await;
    for title in ["un", "deux"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let entry = bench.state(salon).await.id();
    let (wrote, note) = next_wrote(&mut reader).await;
    assert_eq!(wrote, launched("un"));
    delete(&mut alice, note.id).await.unwrap();
    let shown = bench.state(salon).await;
    assert_eq!((shown.id(), shown.titles()), (entry, vec!["un", "deux"]));

    watch(&mut alice, entry).await.unwrap();
    report(&mut alice, entry, PlaybackReport::Blocked)
        .await
        .unwrap();
    // The notes are written in order: nothing comes before that of the next.
    let (wrote, next) = next_wrote(&mut reader).await;
    assert_eq!(wrote, launched("deux"));
    let general = bench.channel("général");
    assert_eq!(history(&mut reader, general).await, [next]);
    bench.server.shutdown().await;
}

/// F563: one message as soon as a playlist is added, with its name and what was
/// really added; its entries leave none, even refused, and each of them is told
/// with its number.
#[tokio::test]
async fn a_playlist_has_a_single_message() {
    let (mut bench, mut program) = music_common::connected().await;
    let (salon, general) = (bench.channel("salon"), bench.channel("général"));
    let mut reader = bench.member("bob").await;
    let mut alice = bench.seated("alice", salon).await;
    for (media, added) in [(PlaybackMedia::Video, 3), (PlaybackMedia::Music, 2)] {
        let request = music_common::start(general, media, music_common::playlist());
        let asked = music_common::accepted(&mut alice, request).await;
        // Private, then too long, for a piece of music.
        let durations = [Some(60), None, Some(7 * 3600), Some(60)];
        program.list(&durations, 80).await;
        let queued = music_common::queued(&mut alice, asked).await;
        assert_eq!(queued, Ok((0, added, 80)));
        let note = next_note(&mut reader).await;
        let expected = PlaybackNote::Playlist(PlaylistNote {
            media,
            playlist_id: PlaylistId::new("PLune-liste").unwrap(),
            title: Some(PreviewTitle::new("Une playlist").unwrap()),
            added: PlaybackCount::new(added).unwrap(),
        });
        assert_eq!(note.content, MessageContent::Playback(expected));
        assert_eq!((note.author_id, note.channel_id), (alice.user_id, general));
        assert_eq!(search(&mut reader, "playlist").await[0].id, note.id);
        if media == PlaybackMedia::Video {
            for left in (0..added).rev() {
                assert_eq!(bench.noted(salon).await, note.id);
                let entry = bench.state(salon).await.id();
                watch(&mut alice, entry).await.unwrap();
                let blocked = PlaybackReport::Blocked;
                report(&mut alice, entry, blocked).await.unwrap();
                assert_eq!(bench.state(salon).await.titles().len(), left as usize);
            }
        }
    }
    // Neither do the pieces of music that are given up.
    music_common::pass(&mut bench, &mut program, 660).await;
    assert_eq!(bench.music(salon).await.current, None);
    let mark = (PlaybackMedia::Video, "repère");
    let queued = music_common::launched(&bench, &mut program, &mut alice, mark).await;
    assert_eq!(queued, Ok((0, 1, 1)));
    assert_eq!(next_wrote(&mut reader).await.0, launched("repère"));
    bench.server.shutdown().await;
}

/// F539, F543: launched in a voice channel that the reader of the message does
/// not see: neither what plays, nor its number, live or after a reconnection.
#[tokio::test]
async fn who_does_not_see_the_voice_channel_learns_nothing_more() {
    let mut bench = Bench::start().await;
    let (hidden, general) = (bench.channel("coulisses"), bench.channel("général"));
    let mut boss = bench.member("chef").await;
    let (address, client) = (bench.server.local_addr(), Client::new());
    let mut bob = Session::open(address, &client, "bob").await;
    promote(&mut bench, &boss).await;
    join(&mut boss, hidden).await.unwrap();
    bench.launch(&mut boss, "Un titre").await.unwrap();
    let number = bench.noted(hidden).await;
    let told = bench.told(&mut bob).await;
    assert_eq!(told.iter().filter(|message| is_note(message)).count(), 1);
    assert_eq!(playback_events(&told), Vec::<&PlaybackEvent>::new());
    let frames = serde_json::to_string(&told).unwrap();
    assert!(!frames.contains("coulisses"), "{frames}");
    let mut bob = Session::open(address, &client, "bob").await;
    assert_eq!(bob.server.playbacks, []);
    let page = history(&mut bob, general).await;
    assert!(page.iter().any(|message| message.id == number));
    bench.server.shutdown().await;
}

/// F543: who sees the voice channel but cannot read the text channel is told a
/// number, and nothing of the message or of its channel.
#[tokio::test]
async fn who_does_not_read_the_message_is_told_its_number_only() {
    let mut bench = Bench::start().await;
    let (salon, general) = (bench.channel("salon"), bench.channel("général"));
    let mut boss = bench.member("chef").await;
    promote(&mut bench, &boss).await;
    reserve(&mut bench, general).await;
    join(&mut boss, salon).await.unwrap();
    let mut bob = bench.seated("bob", salon).await;
    bench.launch(&mut boss, "Un titre").await.unwrap();
    let number = bench.noted(salon).await;
    let entry = bench.state(salon).await.id();
    let skipped = control(&mut boss, entry, PlaybackAction::Skip).await;
    skipped.unwrap();
    let mut numbers = Vec::new();
    loop {
        let message = bob.next().await;
        assert!(!is_note(&message));
        if let ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            media: PlaybackMedia::Video,
            current,
            ..
        }) = message
        {
            match current {
                Some(current) => numbers.push(current.note),
                None if numbers.is_empty() => {}
                None => break,
            }
        }
    }
    assert_eq!(numbers, [None, Some(number)]);
    bench.server.shutdown().await;
}
