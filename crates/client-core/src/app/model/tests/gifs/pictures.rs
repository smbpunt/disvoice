//! Pictures of the shown GIFs (F250): thumbnails asked with the page that
//! brings them, only those near the visible zone fetched, those that
//! arrived kept within a budget, one GIF playing at
//! a time (thread included), everything let go when the tab closes, a
//! failed thumbnail asked again with the next session.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{FileSize, GifItem, Role};

use super::super::Harness;
use super::super::pictures::{cancels, file_id, picture, thread};
use super::super::pins::{SERVER, opened};
use super::{answer, asked, cancelled, fetched, gif, gif_id, gif_tab, picker};
use crate::app::intent::{Field, GifIntent, Intent, PictureIntent, ReactIntent};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::GifListBody;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

fn items(count: usize) -> Vec<GifItem> {
    (0..count).map(|index| gif(&format!("g{index}"))).collect()
}

fn near(ids: &[&str]) -> Intent {
    Intent::Gifs(GifIntent::Near(ids.iter().map(|id| gif_id(id)).collect()))
}

fn arrived(harness: &mut Harness, id: &str, part: FetchPart) {
    let event = TransferEvent::GifFetched {
        server: SERVER,
        gif: gif_id(id),
        part,
        bytes: Arc::from(&b"GIF89a"[..]),
    };
    harness.model.transfer_event(event, &harness.states);
}

fn playing(harness: &Harness) -> Vec<String> {
    match picker(harness).gifs.unwrap().list.body {
        GifListBody::Cells(cells) => cells
            .into_iter()
            .filter(|cell| cell.animation.is_some())
            .map(|cell| cell.gif.as_str().to_owned())
            .collect(),
        GifListBody::Empty(_) => Vec::new(),
    }
}

/// F250: the thumbnails of a page are asked in the turn its answer
/// arrives (the first screen until the list drew a row), not at the next
/// action.
#[test]
fn thumbnails_are_asked_with_the_page() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    let commands = answer(&mut harness, ticket, vec![gif("a"), gif("b")], None);
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["a", "b"]);
    // The same list drawn: nothing asked twice.
    assert!(fetched(&harness.intent(near(&["a", "b"])), FetchPart::Thumbnail).is_empty());
}

/// F250: however many pages were loaded, only the thumbnails of the rows
/// drawn are fetched; the fetches of those scrolled away are cancelled,
/// and asked again when drawn again.
#[test]
fn only_the_thumbnails_near_the_visible_zone_are_fetched() {
    let mut harness = opened(Role::Member);
    let mut ticket = gif_tab(&mut harness);
    for page in 0..5 {
        let page_items = items(120)[page * 24..(page + 1) * 24].to_vec();
        answer(&mut harness, ticket, page_items, Some("more"));
        let commands = harness.intent(Intent::Gifs(GifIntent::More));
        if let Some((next, _)) = asked(&commands).first() {
            ticket = *next;
        }
    }
    assert_eq!(super::shown(&harness).len(), 120);
    let pictures = &harness.model.files.gifs.pictures;
    assert!(
        pictures.held() <= 24,
        "first screen only: {}",
        pictures.held()
    );
    let visible = ["g60", "g61", "g62", "g63", "g64", "g65"];
    let commands = harness.intent(near(&visible));
    assert_eq!(fetched(&commands, FetchPart::Thumbnail).len(), 6);
    assert_eq!(
        cancelled(&commands, FetchPart::Thumbnail).len(),
        24,
        "first screen asked"
    );
    assert_eq!(harness.model.files.gifs.pictures.held(), 6);
    let commands = harness.intent(near(&["g0"]));
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["g0"]);
    assert_eq!(harness.model.files.gifs.pictures.held(), 1);
}

/// The first screen of GIFs "a" to "e", the thumbnails of the first four
/// arrived with this weight.
fn screen(weight: usize) -> Harness {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    let list = ["a", "b", "c", "d", "e"].map(gif).to_vec();
    answer(&mut harness, ticket, list, None);
    for id in ["a", "b", "c", "d"] {
        thumbnail(&mut harness, id, weight);
    }
    harness
}

fn thumbnail(harness: &mut Harness, id: &str, weight: usize) {
    let event = TransferEvent::GifFetched {
        server: SERVER,
        gif: gif_id(id),
        part: FetchPart::Thumbnail,
        bytes: vec![0; weight].into(),
    };
    harness.model.transfer_event(event, &harness.states);
}

fn thumbnails_asked(harness: &mut Harness, ids: &[&str]) -> Vec<String> {
    fetched(&harness.intent(near(ids)), FetchPart::Thumbnail)
}

/// A thumbnail scrolled away, or of a former search, is drawn again
/// without a request until the tab closes.
#[test]
fn a_thumbnail_seen_again_is_not_asked_again_while_the_tab_is_open() {
    let mut harness = screen(100);
    assert!(thumbnails_asked(&mut harness, &["a"]).is_empty());
    assert!(thumbnails_asked(&mut harness, &["c", "d"]).is_empty());
    let search = |text: &str| Intent::Edit(Field::EmojiSearch, text.into());
    let searched = harness.intent(search("chat"));
    let (ticket, _) = asked(&searched)[0];
    let commands = answer(&mut harness, ticket, vec![gif("b"), gif("f")], None);
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["f"]);
    // Closed: everything leaves, and is asked again.
    harness.intent(Intent::React(ReactIntent::ClosePicker));
    assert_eq!(harness.model.files.gifs.pictures.kept_bytes(), 0);
    let ticket = gif_tab(&mut harness);
    let commands = answer(&mut harness, ticket, vec![gif("a")], None);
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["a"]);
}

/// 8 MiB at most: those drawn longest ago leave first, never those drawn
/// now.
#[test]
fn beyond_the_budget_the_thumbnails_drawn_longest_ago_leave() {
    const MIB: usize = 1024 * 1024;
    let mut harness = screen(2 * MIB);
    let kept = |harness: &Harness| harness.model.files.gifs.pictures.kept_bytes();
    thumbnails_asked(&mut harness, &["a", "b"]);
    thumbnails_asked(&mut harness, &["b", "d"]);
    assert_eq!(thumbnails_asked(&mut harness, &["d", "e"]), ["e"]);
    assert_eq!(kept(&harness), 8 * MIB, "full, e on its way");
    thumbnail(&mut harness, "e", 2 * MIB);
    assert_eq!(kept(&harness), 8 * MIB);
    let all = ["a", "b", "c", "d", "e"];
    assert_eq!(thumbnails_asked(&mut harness, &all), ["c"]);
}

/// F250: one GIF plays at a time; it stops when the pointer leaves, when
/// it is scrolled away, and a GIF too large never plays.
#[test]
fn one_gif_plays_and_stops_when_scrolled_away() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    let mut large = gif("big");
    large.size = FileSize::new(40 * 1024 * 1024).unwrap();
    answer(&mut harness, ticket, vec![gif("a"), gif("b"), large], None);
    harness.intent(near(&["a", "b", "big"]));
    let commands = harness.intent(Intent::Gifs(GifIntent::Hover(gif_id("big"))));
    assert!(fetched(&commands, FetchPart::Whole).is_empty(), "too large");
    let commands = harness.intent(Intent::Gifs(GifIntent::Hover(gif_id("a"))));
    assert_eq!(fetched(&commands, FetchPart::Whole), ["a"]);
    arrived(&mut harness, "a", FetchPart::Whole);
    assert_eq!(playing(&harness), ["a"]);
    let commands = harness.intent(Intent::Gifs(GifIntent::Hover(gif_id("b"))));
    assert_eq!(fetched(&commands, FetchPart::Whole), ["b"]);
    assert!(playing(&harness).is_empty(), "a stopped, b not there yet");
    // b scrolled away before it arrived: its fetch is cancelled.
    let commands = harness.intent(near(&["a"]));
    assert_eq!(cancelled(&commands, FetchPart::Whole), ["b"]);
    assert!(harness.model.files.gifs.pictures.hovered.is_none());
}

/// F241, F250: one GIF plays, thread and tab together: the "GIF" tab
/// stops the GIF of the thread, which no longer plays under it.
#[test]
fn the_gif_tab_stops_the_gif_of_the_thread() {
    let mut harness = thread();
    harness.intent(picture(PictureIntent::Hover(file_id(2))));
    harness.intent(Intent::React(ReactIntent::OpenForDraft));
    let commands = harness.intent(Intent::Gifs(GifIntent::ShowTab));
    assert_eq!(cancels(&commands), [(2, FetchPart::Whole)]);
    let commands = harness.intent(picture(PictureIntent::Hover(file_id(2))));
    assert!(super::super::pictures::fetches(&commands).is_empty());
}

/// F250: the tab closed, its pictures leave memory and the fetches on
/// their way are cancelled.
#[test]
fn closing_the_tab_lets_everything_go() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    answer(&mut harness, ticket, vec![gif("a"), gif("b")], None);
    arrived(&mut harness, "a", FetchPart::Thumbnail);
    harness.intent(Intent::Gifs(GifIntent::Hover(gif_id("a"))));
    let commands = harness.intent(Intent::React(ReactIntent::ClosePicker));
    assert_eq!(cancelled(&commands, FetchPart::Thumbnail), ["b"]);
    assert_eq!(cancelled(&commands, FetchPart::Whole), ["a"]);
    let gifs = &harness.model.files.gifs;
    assert_eq!(gifs.pictures.held(), 0);
    assert!(gifs.pictures.hovered.is_none());
    assert!(gifs.browse.is_none());
}

/// A thumbnail that failed is not asked again in that session, not even
/// by a new list; after a reconnection it is.
#[test]
fn a_failed_thumbnail_is_asked_again_with_the_next_session() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    answer(&mut harness, ticket, vec![gif("a")], None);
    let failed = TransferEvent::GifFetchFailed {
        server: SERVER,
        gif: gif_id("a"),
        part: FetchPart::Thumbnail,
    };
    harness.model.transfer_event(failed, &harness.states);
    assert!(fetched(&harness.intent(near(&["a"])), FetchPart::Thumbnail).is_empty());
    harness.intent(Intent::React(ReactIntent::ClosePicker));
    let ticket = gif_tab(&mut harness);
    let commands = answer(&mut harness, ticket, vec![gif("a")], None);
    assert!(
        fetched(&commands, FetchPart::Thumbnail).is_empty(),
        "same session"
    );
    reconnect(&mut harness);
    let ticket = gif_tab(&mut harness);
    let commands = answer(&mut harness, ticket, vec![gif("a")], None);
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["a"]);
}

fn reconnect(harness: &mut Harness) {
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
}

/// A request cut with the connection, never answered, holds nothing back:
/// once back, the tab asks its page again.
#[test]
fn a_request_cut_with_the_connection_holds_nothing_back() {
    let mut harness = opened(Role::Member);
    gif_tab(&mut harness);
    reconnect(&mut harness);
    assert!(!harness.model.files.gifs.fetcher.busy(SERVER));
    gif_tab(&mut harness);
}
