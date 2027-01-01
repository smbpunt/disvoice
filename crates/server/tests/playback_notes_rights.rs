//! Where a note of a playback is left or not, and what removes it, against a
//! real server (F539, F540): the right to write of the person who launched,
//! read when the note is left; the retention, the cleanups and the deletion
//! of the channel, without a row left behind.

mod common;
mod direct_common;
mod files_common;
mod note_common;
mod play_common;
mod preview_common;
mod raw_common;
mod storage_common;
mod youtube_common;

use common::settings::{Whom, allow, set_in};
use direct_common::{direct_with, list};
use disvoice_client_core::Role;
use disvoice_protocol::{
    BanDuration, ChannelAction, ChannelId, CleanupAction, ClientMessage, ErrorCode,
    PlaybackOutcome, PlaybackTarget, Retention, ServerMessage,
};
use files_common::Session;
use note_common::{Bench, Wrote, is_note, next_wrote, play, rows_left, skip, video_id};
use play_common::{Refused, join, launch, video};
use preview_common::received;
use storage_common::{DAY, apply, history, messages_of, messages_until, pin, set_retention};

/// Titles of the notes of `channel`, from oldest to newest, read by an admin.
async fn titles(admin: &mut Session, channel: ChannelId) -> Vec<String> {
    let page = history(admin, channel).await;
    let notes = page.iter().rev();
    notes
        .map(|m| {
            let disvoice_protocol::MessageContent::Playback(note) = &m.content else {
                panic!("note expected, got {m:?}")
            };
            note_common::left(note).0.to_owned()
        })
        .collect()
}

async fn set_role(admin: &mut Session, target: &Session, role: Role) {
    let user_id = target.user_id;
    let request = common::roles::set_role(user_id, role);
    admin.ask(request).await.0.unwrap();
}

/// The admin reads the notes up to this one: those ordered before are written,
/// or never will be.
async fn read_until(admin: &mut Session, title: &str) {
    loop {
        let (Wrote::Left(read, _) | Wrote::Corrected(read, _)) = next_wrote(admin).await.0;
        if read == title {
            return;
        }
    }
}

/// F539: the channel reserved since the launch, the admin demoted since: no
/// note, for nobody; the right back, the notes too. A reserved channel tells
/// its notes to the admins only.
#[tokio::test]
async fn no_note_where_the_requester_no_longer_writes() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    let other = bench.admin.channel("autre");
    let reserve = |audience| set_in(general, allow(ChannelAction::View, audience));
    let first = bench.launch(general, "public").await;
    let entry = bench.launch(general, "réservé").await;
    let mark = bench.launch(other, "repère un").await;
    let reserved = reserve(Whom::Admins);
    bench.admin.ask(reserved).await.0.unwrap();
    skip(&mut bench.alice, first).await;
    skip(&mut bench.alice, entry).await;
    read_until(&mut bench.admin, "repère un").await;
    skip(&mut bench.alice, mark).await;

    set_role(&mut bench.admin, &bench.alice, Role::Admin).await;
    let first = bench.launch(general, "admin").await;
    read_until(&mut bench.admin, "admin").await;
    let entry = bench.launch(general, "rétrogradée").await;
    let mark = bench.launch(other, "repère deux").await;
    set_role(&mut bench.admin, &bench.alice, Role::Member).await;
    skip(&mut bench.alice, first).await;
    skip(&mut bench.alice, entry).await;
    read_until(&mut bench.admin, "repère deux").await;
    skip(&mut bench.alice, mark).await;

    let open = reserve(Whom::Everyone);
    bench.admin.ask(open).await.0.unwrap();
    bench.leave(general, "rouvert").await;
    for title in ["public", "repère un", "repère deux", "rouvert"] {
        let launched = Wrote::Left(title.to_owned(), PlaybackOutcome::Launched);
        assert_eq!(next_wrote(&mut bench.bob).await.0, launched);
    }
    let left = titles(&mut bench.admin, general).await;
    assert_eq!(left, ["public", "admin", "rouvert"]);
    bench.previews.server.shutdown().await;
}

/// F605, X200: « Écrire » lost since the launch: what plays goes on, without a
/// note; found again, with one.
#[tokio::test]
async fn no_note_without_the_right_to_write() {
    let mut bench = Bench::start().await;
    let (general, other) = (bench.general, bench.admin.channel("autre"));
    let write = |whom| set_in(general, allow(ChannelAction::Write, whom));
    let first = bench.launch(general, "permis").await;
    let entry = bench.launch(general, "muet").await;
    let mark = bench.launch(other, "repère").await;
    bench.admin.ask(write(Whom::Admins)).await.0.unwrap();
    // Each one still plays in turn: a skip acts on the current one only.
    for entry in [first, entry] {
        skip(&mut bench.alice, entry).await;
    }
    read_until(&mut bench.admin, "repère").await;
    skip(&mut bench.alice, mark).await;
    bench.admin.ask(write(Whom::Everyone)).await.0.unwrap();
    bench.leave(general, "rouvert").await;
    let left = titles(&mut bench.admin, general).await;
    assert_eq!(left, ["permis", "rouvert"]);
    bench.previews.server.shutdown().await;
}

/// F539: gone from the server, the requester still leaves the note of what
/// plays; banned, no longer.
#[tokio::test]
async fn a_requester_gone_leaves_a_note_unless_banned() {
    let mut bench = Bench::start().await;
    let (alice, general) = (bench.alice.user_id, bench.general);
    join(&mut bench.bob, bench.voice).await.unwrap();
    let first = bench.launch(general, "présente").await;
    let second = bench.launch(general, "partie").await;
    bench.launch(general, "bannie").await;
    let kick = ClientMessage::Kick { user_id: alice };
    bench.admin.ask(kick).await.0.unwrap();
    skip(&mut bench.bob, first).await;
    read_until(&mut bench.admin, "partie").await;
    let ban = ClientMessage::Ban {
        user_id: alice,
        duration: BanDuration::Permanent,
    };
    bench.admin.ask(ban).await.0.unwrap();
    skip(&mut bench.bob, second).await;
    let quiet = std::time::Duration::from_millis(300);
    let told = received(&mut bench.admin, quiet).await;
    assert!(!told.iter().any(is_note), "{told:?}");
    let left = titles(&mut bench.admin, general).await;
    assert_eq!(left, ["présente", "partie"]);
    bench.previews.server.shutdown().await;
}

/// F516, F539: nothing is launched from a conversation, and a deleted channel
/// takes no note.
#[tokio::test]
async fn no_note_in_a_conversation_nor_a_deleted_channel() {
    let mut bench = Bench::start().await;
    let other = bench.admin.channel("autre");
    let direct = direct_with(&mut bench.alice, bench.bob.user_id).await;
    let video_id = video_id();
    let request = video(direct, PlaybackTarget::Video { video_id });
    let refused = launch(&mut bench.alice, request).await.0;
    assert_eq!(refused, Err(Refused::Error(ErrorCode::InvalidState)));
    let first = bench.launch(other, "avant").await;
    read_until(&mut bench.admin, "avant").await;
    let entry = bench.launch(other, "supprimé").await;
    let delete = ClientMessage::DeleteChannel { channel_id: other };
    bench.admin.ask(delete).await.0.unwrap();
    skip(&mut bench.alice, first).await;
    play(&mut bench.alice, entry).await;
    assert_eq!(history(&mut bench.alice, direct).await, []);
    let avant = Wrote::Left("avant".into(), PlaybackOutcome::Launched);
    assert_eq!(next_wrote(&mut bench.bob).await.0, avant);
    let quiet = std::time::Duration::from_millis(300);
    for session in [&mut bench.alice, &mut bench.bob, &mut bench.admin] {
        assert!(!received(session, quiet).await.iter().any(is_note));
    }
    // The conversation did not even appear for the other member (F322).
    assert_eq!(list(&mut bench.bob).await.conversations, []);
    bench.previews.server.shutdown().await;
    assert_eq!(rows_left(bench.previews.data.path()), (0, 0));
}

/// F258, F540: a note leaves with the messages of its channel, not with
/// their files; pinned, it stays. Emptying the channel removes it too.
#[tokio::test]
async fn notes_follow_the_retention_and_the_cleanups() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    let admin = &mut bench.admin;
    let files_only = (Retention::Days7, Retention::Forever);
    set_retention(admin, general, files_only).await.unwrap();
    bench.note_of_alice("vieux").await;
    let pinned = bench.note_of_alice("épinglé").await;
    pin(&mut bench.admin, pinned.id).await;
    bench.previews.clock.advance_seconds(8 * DAY);
    bench.note_of_alice("récent").await;
    let all = CleanupAction::ChannelFiles {
        channel_id: general,
    };
    let count = apply(&mut bench.admin, all).await.unwrap();
    assert_eq!((count.messages, count.files), (0, 0));
    assert_eq!(messages_of(&mut bench.admin, general).await, 3);

    let week = (Retention::Days7, Retention::Days7);
    let admin = &mut bench.admin;
    set_retention(admin, general, week).await.unwrap();
    messages_until(admin, general, 2).await;
    assert_eq!(titles(admin, general).await, ["épinglé", "récent"]);
    let empty = CleanupAction::ChannelMessages {
        channel_id: general,
    };
    let count = apply(admin, empty).await.unwrap();
    assert_eq!((count.messages, count.files), (2, 0));
    bench.previews.server.shutdown().await;
    assert_eq!(rows_left(bench.previews.data.path()), (0, 0));
}

/// F540: the channel deleted, its notes go with it, words of the search
/// included.
#[tokio::test]
async fn notes_leave_with_their_channel() {
    let mut bench = Bench::start().await;
    let general = bench.general;
    bench.note_of_alice("Un titre").await;
    let delete = ClientMessage::DeleteChannel {
        channel_id: general,
    };
    bench.admin.ask(delete).await.0.unwrap();
    bench
        .bob
        .wait_for(|m| matches!(m, ServerMessage::LayoutChanged { .. }))
        .await;
    bench.previews.server.shutdown().await;
    assert_eq!(rows_left(bench.previews.data.path()), (0, 0));
}
