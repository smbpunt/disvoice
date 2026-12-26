//! What the photo measure shows without a window (T114): the real model
//! on the thread of 50 members asks for each picture once, keeps them
//! within its bound, and each decodes at the size the thread and the
//! members column draw. The figures are printed: run with `--release
//! --nocapture` to read them.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    AvatarId, ChannelId, FileId, MessageId, Nickname, OnlineUser, Role, ServerMessage, Status,
    UserId,
};

use super::super::assets::THREAD_LEN;
use super::super::{Bench, MEASURED_SERVER, message};
use super::{AUTHORS, MeasureCase, make};
use crate::app::intent::Intent;
use crate::app::view::MainView;
use crate::files::display::{decode_photo, photo_side};
use crate::files::photos::BUDGET_BYTES;
use crate::servers::{ServerEvent, ServerEventKind};

/// Messages loaded and members online of the long thread.
const LOADED: u64 = 2_000;
const ONLINE: u64 = 500;
/// Passes measured.
const PASSES: u64 = 200;

/// Diameter of the avatars of the thread and of the members column.
const DRAWN: f32 = 36.;

#[test]
fn the_photo_thread_measured_without_a_window() {
    let mut bench = Bench::new(MeasureCase::Photos).expect("bench");
    bench.photos = make(MeasureCase::Photos).expect("pictures");
    bench.serve_connection();
    let encoded: usize = bench.photos.values().map(|bytes| bytes.len()).sum();
    let commands = bench
        .model
        .handle_intent(Intent::SelectServer(MEASURED_SERVER), &bench.table);
    bench.serve(commands);
    let view = bench.view();
    let MainView::Server(server) = &view.main else {
        panic!("thread expected");
    };
    let chat = server.chat().expect("thread");
    let missing_in_thread = chat
        .messages
        .iter()
        .filter(|message| message.author_photo.is_none())
        .count();
    let missing_in_list = server
        .members
        .members
        .iter()
        .filter(|member| member.user.get() != 1 && member.photo.is_none())
        .count();

    let side = photo_side(DRAWN);
    let mut decoded = 0;
    let mut times = Vec::new();
    for (_, bytes) in &view.photos {
        let begun = Instant::now();
        let frame = decode_photo(bytes, side).expect("decoded");
        times.push(begun.elapsed().as_secs_f64() * 1000.0);
        decoded += frame.buffer().len();
    }
    times.sort_by(f64::total_cmp);
    let kept = bench.model.files.photos.kept_bytes();
    println!(
        "photo measure: requests={} kept_pictures={} kept_encoded_kib={:.0} \
         served_encoded_kib={:.0} side_px={side} decoded_images={} decoded_kib={:.0} \
         decode_ms_median={:.3} decode_ms_max={:.3} missing_in_thread={missing_in_thread} \
         missing_in_list={missing_in_list}",
        bench.photo_requests,
        bench.model.files.photos.len(),
        kept as f64 / 1024.0,
        encoded as f64 / 1024.0,
        times.len(),
        decoded as f64 / 1024.0,
        times[times.len() / 2],
        times[times.len() - 1],
    );
    let authors = usize::try_from(AUTHORS).expect("50");
    assert_eq!(bench.photo_requests, authors, "each picture asked for once");
    assert_eq!(view.photos.len(), authors);
    assert_eq!((missing_in_thread, missing_in_list), (0, 0));
    assert_eq!(decoded, authors * (side * side * 4) as usize);
}

/// Member `index` of the long thread (from 0), with their picture.
fn long_author(index: u64) -> (UserId, Nickname, AvatarId) {
    let id = 2 + index % ONLINE;
    let user = UserId::new(id).expect("user");
    let nickname = Nickname::new(format!("member{id}")).expect("nickname");
    (
        user,
        nickname,
        AvatarId::new(format!("m{id}")).expect("avatar"),
    )
}

/// The bench on its thread, then 500 members online and 2,000 messages
/// loaded, each written by one of them in turn.
fn long_thread() -> Bench {
    let mut bench = Bench::new(MeasureCase::Photos).expect("bench");
    bench.photos = make(MeasureCase::Photos).expect("pictures");
    for index in AUTHORS..ONLINE {
        let (_, _, avatar) = long_author(index);
        let (_, _, like) = long_author(index % AUTHORS);
        let bytes = bench.photos[like.as_str()].clone();
        bench.photos.insert(avatar.as_str().to_owned(), bytes);
    }
    bench.serve_connection();
    let commands = bench
        .model
        .handle_intent(Intent::SelectServer(MEASURED_SERVER), &bench.table);
    bench.serve(commands);
    let channel = ChannelId::new(1).expect("channel");
    let state = bench.table.0.as_mut().expect("state");
    for index in AUTHORS..ONLINE {
        let (user_id, nickname, avatar) = long_author(index);
        let user = OnlineUser {
            user_id,
            nickname,
            role: Role::Member,
            status: Status::Online,
            avatar: Some(avatar),
        };
        state.apply(&ServerMessage::UserConnected { user });
    }
    for index in THREAD_LEN..LOADED {
        let file = FileId::new(index + 1).expect("file");
        let mut written =
            message(MeasureCase::Photos, (channel, index), file, false).expect("message");
        let (author_id, author_nickname, avatar) = long_author(index);
        (written.author_id, written.author_nickname) = (author_id, author_nickname);
        written.author_avatar = Some(avatar);
        state.apply(&ServerMessage::MessageCreated { message: written });
    }
    let event = ServerEvent {
        server: MEASURED_SERVER,
        kind: ServerEventKind::Synchronized,
    };
    let commands = bench.model.handle_event(&event, &bench.table);
    bench.serve(commands);
    bench
}

fn median_us(mut times: Vec<Duration>) -> (f64, f64) {
    times.sort();
    let micros = |time: Duration| time.as_secs_f64() * 1e6;
    (
        micros(times[times.len() / 2]),
        micros(times[times.len() - 1]),
    )
}

/// The cost of one pass of the pictures (`settle_photos`) with 2,000
/// messages loaded and 500 members online: when the thread drew other
/// rows (the members wanted are read again), and when nothing that
/// counts changed (the inputs compared, nothing read).
#[test]
fn a_photo_pass_measured_on_a_long_thread() {
    let mut bench = long_thread();
    let channel = ChannelId::new(1).expect("channel");
    let state = bench.table.0.as_ref().expect("state");
    assert_eq!(state.messages(channel).len() as u64, LOADED);
    assert_eq!(state.users().len() as u64, ONLINE + 1);
    let (mut full, mut same) = (Vec::new(), Vec::new());
    for pass in 0..PASSES {
        // Twelve rows drawn, a little higher each time: a scroll.
        let top = LOADED - 12 - pass * 5;
        let rows = (top..top + 12)
            .map(|id| MessageId::new(id).expect("message"))
            .collect();
        bench
            .model
            .rows_drawn((MEASURED_SERVER, channel), channel, rows);
        let begun = Instant::now();
        let commands = bench.model.settle_photos(&bench.table);
        full.push(begun.elapsed());
        bench.serve(commands);
        let begun = Instant::now();
        let again = bench.model.settle_photos(&bench.table);
        same.push(begun.elapsed());
        assert!(again.is_empty(), "the same screen asks nothing");
    }
    let (full_median, full_max) = median_us(full);
    let (same_median, same_max) = median_us(same);
    println!(
        "photo pass: messages_loaded={LOADED} online={} full_pass_us_median={full_median:.1} \
         full_pass_us_max={full_max:.1} unchanged_pass_us_median={same_median:.1} \
         unchanged_pass_us_max={same_max:.1} requests={} kept_pictures={} kept_kib={:.0}",
        ONLINE + 1,
        bench.photo_requests,
        bench.model.files.photos.len(),
        bench.model.files.photos.kept_bytes() as f64 / 1024.0,
    );
    // 500 pictures of about 70 KiB pass the budget: the column's first
    // and the rows drawn are kept; a member scrolled into view is asked
    // for again only once their picture left, at most once per row.
    assert!(bench.model.files.photos.kept_bytes() <= BUDGET_BYTES);
    assert!(bench.photo_requests as u64 <= ONLINE + PASSES * 5 + 12);
}
