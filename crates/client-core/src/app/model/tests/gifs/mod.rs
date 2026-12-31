//! GIF library, model side (F250 to F252): where the tab is shown, pages
//! asked one at a time per server, late answers dropped, the send, the
//! pictures kept near the visible zone, the admin menu and the imports.

mod admin;
mod library;
mod pictures;
mod send;

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, ErrorCode, FilePolicy, FileRequest, FileSize, GifCursor, GifId, GifItem,
    GifLibraryState, GifName, GifPage, PixelSize, RequestId, ServerMessage,
};

use super::Harness;
use super::attach::set_files;
use super::pins::{SERVER, chat, opened};
use crate::app::command::{Asked, Command};
use crate::app::intent::{Field, GifIntent, Intent, ReactIntent};
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::{EmojiPickerView, GifListBody, GifListFooter};
use crate::servers::{ConnectionStatus, RequestError, ServerEventKind, ServerId};

pub(super) fn gif_id(id: &str) -> GifId {
    GifId::new(id).unwrap()
}

/// A GIF of 200 × 150 and 4 KiB, named "chat {id}".
pub(super) fn gif(id: &str) -> GifItem {
    GifItem {
        id: gif_id(id),
        name: GifName::new(format!("chat {id}")).unwrap(),
        size: FileSize::new(4_096).unwrap(),
        width: PixelSize::new(200).unwrap(),
        height: PixelSize::new(150).unwrap(),
    }
}

pub(super) fn picker(harness: &Harness) -> EmojiPickerView {
    chat(harness).picker.expect("open picker")
}

/// Tickets and searches of the pages asked among the effects.
pub(super) fn asked(commands: &[Command]) -> Vec<(u64, Option<String>)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Ask {
                message: ClientMessage::Files(FileRequest::FetchGifs(fetch)),
                asked: Asked::Gifs(ticket),
                ..
            } => Some((
                *ticket,
                fetch.query.as_ref().map(|query| query.as_str().to_owned()),
            )),
            _ => None,
        })
        .collect()
}

/// Cursors of the pages asked among the effects.
fn cursors(commands: &[Command]) -> Vec<Option<String>> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Ask {
                message: ClientMessage::Files(FileRequest::FetchGifs(fetch)),
                ..
            } => Some(
                fetch
                    .cursor
                    .as_ref()
                    .map(|cursor| cursor.as_str().to_owned()),
            ),
            _ => None,
        })
        .collect()
}

/// GIFs whose `part` is fetched among the effects.
pub(super) fn fetched(commands: &[Command], part: FetchPart) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::FetchGif(order) if order.part == part => Some(order.gif.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// GIFs whose `part` stops being fetched among the effects.
pub(super) fn cancelled(commands: &[Command], part: FetchPart) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::CancelGifFetch { gif, part: at, .. } if *at == part => {
                Some(gif.as_str().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// The page of `ticket` arrives from `server`; its effects.
pub(super) fn answer_from(
    harness: &mut Harness,
    server: ServerId,
    ticket: u64,
    (items, next): (Vec<GifItem>, Option<&str>),
) -> Vec<Command> {
    let page = ServerMessage::Gifs(GifPage {
        request_id: RequestId(0),
        items,
        next: next.map(|cursor| GifCursor::new(cursor).unwrap()),
    });
    let commands =
        harness
            .model
            .reply_arrived(server, (Asked::Gifs(ticket), Ok(page)), &harness.states);
    harness.apply_local(&commands);
    commands
}

pub(super) fn answer(
    harness: &mut Harness,
    ticket: u64,
    items: Vec<GifItem>,
    next: Option<&str>,
) -> Vec<Command> {
    answer_from(harness, SERVER, ticket, (items, next))
}

pub(super) fn shown(harness: &Harness) -> Vec<String> {
    let gifs = picker(harness).gifs.expect("GIF tab shown");
    match gifs.list.body {
        GifListBody::Cells(cells) => cells.into_iter().map(|cell| cell.name).collect(),
        GifListBody::Empty(_) => Vec::new(),
    }
}

/// Picker of the draft open on the "GIF" tab; the ticket of its first page.
pub(super) fn gif_tab(harness: &mut Harness) -> u64 {
    harness.intent(Intent::React(ReactIntent::OpenForDraft));
    let commands = harness.intent(Intent::Gifs(GifIntent::ShowTab));
    let pages = asked(&commands);
    assert_eq!(pages.len(), 1, "{commands:?}");
    assert_eq!(pages[0].1, None, "most sent first");
    pages[0].0
}

/// F250, F252: the tab shows where the library is enabled; disabled
/// meanwhile, the picker goes back to the emojis and the list leaves.
#[test]
fn gif_tab_is_absent_when_the_library_is_disabled() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    assert!(picker(&harness).gif_tab.is_some());
    answer(&mut harness, ticket, vec![gif("a")], None);
    assert_eq!(shown(&harness), ["chat a"]);
    let disabled = ServerMessage::GifLibraryChanged {
        state: GifLibraryState::Disabled,
    };
    let commands = harness.message(SERVER, disabled);
    assert_eq!(cancelled(&commands, FetchPart::Thumbnail), ["a"]);
    let view = picker(&harness);
    assert!(view.gif_tab.is_none());
    assert!(view.gifs.is_none());
    let commands = harness.intent(Intent::Gifs(GifIntent::ShowTab));
    assert!(asked(&commands).is_empty());
    assert!(picker(&harness).gifs.is_none());
}

/// F250, F236: a channel where I may not send files has no "GIF" tab.
#[test]
fn gif_tab_is_absent_where_i_may_not_send_files() {
    let mut harness = opened(Role::Member);
    set_files(&mut harness, FilePolicy::Admins);
    harness.intent(Intent::React(ReactIntent::OpenForDraft));
    assert!(picker(&harness).gif_tab.is_none());
    let commands = harness.intent(Intent::Gifs(GifIntent::ShowTab));
    assert!(asked(&commands).is_empty());
    assert!(picker(&harness).gifs.is_none());
    // An admin may: the tab is there.
    let mut admin = opened(Role::Admin);
    set_files(&mut admin, FilePolicy::Admins);
    admin.intent(Intent::React(ReactIntent::OpenForDraft));
    assert!(picker(&admin).gif_tab.is_some());
}

/// F250: one page asked at a time; the search typed meanwhile goes out
/// once the first answer came, and that answer, of another search, is
/// never shown.
#[test]
fn one_request_at_a_time_and_late_answers_are_dropped() {
    let mut harness = opened(Role::Member);
    let first = gif_tab(&mut harness);
    let commands = harness.intent(Intent::Edit(Field::EmojiSearch, "ch".into()));
    assert!(asked(&commands).is_empty(), "one request at a time");
    let commands = harness.intent(Intent::Edit(Field::EmojiSearch, "chat".into()));
    assert!(asked(&commands).is_empty());
    assert!(harness.model.files.gifs.fetcher.busy(SERVER));
    // The late answer of the most sent: dropped, the search goes out.
    let commands = answer(&mut harness, first, vec![gif("old")], None);
    let pages = asked(&commands);
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].1.as_deref(), Some("chat"));
    assert!(shown(&harness).is_empty());
    // An answer of an unknown ticket, or of another server, changes nothing.
    answer(&mut harness, pages[0].0 + 7, vec![gif("stray")], None);
    answer_from(
        &mut harness,
        ServerId(9),
        pages[0].0,
        (vec![gif("x")], None),
    );
    assert!(shown(&harness).is_empty());
    assert!(harness.model.files.gifs.fetcher.busy(SERVER));
    answer(&mut harness, pages[0].0, vec![gif("b")], Some("next"));
    assert_eq!(shown(&harness), ["chat b"]);
    // "See more": the page after, by the cursor returned as is.
    let commands = harness.intent(Intent::Gifs(GifIntent::More));
    assert_eq!(cursors(&commands), [Some("next".to_owned())]);
    let more = asked(&commands);
    answer(&mut harness, more[0].0, vec![gif("c")], None);
    assert_eq!(shown(&harness), ["chat b", "chat c"]);
}

/// F250: one request at a time per server: a request on its way to
/// another server does not hold back the list of this one.
#[test]
fn one_request_at_a_time_per_server() {
    let mut harness = opened(Role::Member);
    let first = gif_tab(&mut harness);
    harness.connect_in_background(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::SelectChannel(super::channel(super::ANNONCES)));
    let second = gif_tab(&mut harness);
    assert_ne!(first, second);
    assert!(harness.model.files.gifs.fetcher.busy(SERVER));
    // The late page of the first server is not shown here.
    answer(&mut harness, first, vec![gif("un")], None);
    answer_from(&mut harness, ServerId(2), second, (vec![gif("deux")], None));
    assert_eq!(shown(&harness), ["chat deux"]);
}

/// F250: a refused page says so and "Retry" asks it again with the same
/// cursor; a cursor the server no longer reads restarts from the first
/// page.
#[test]
fn a_refused_page_can_be_retried() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    answer(&mut harness, ticket, vec![gif("a")], Some("p2"));
    let more = asked(&harness.intent(Intent::Gifs(GifIntent::More)))[0].0;
    let lost = Err(RequestError::Interrupted);
    harness
        .model
        .reply_arrived(SERVER, (Asked::Gifs(more), lost), &harness.states);
    let footer = picker(&harness).gifs.unwrap().list.footer;
    let GifListFooter::Failed { text, .. } = footer else {
        panic!("{footer:?}");
    };
    assert!(text.starts_with("GIF non chargés"), "{text}");
    let commands = harness.intent(Intent::Gifs(GifIntent::Retry));
    assert_eq!(cursors(&commands), [Some("p2".to_owned())]);
    let again = asked(&commands)[0].0;
    let stale = Err(RequestError::Rejected(ErrorCode::MalformedMessage));
    harness
        .model
        .reply_arrived(SERVER, (Asked::Gifs(again), stale), &harness.states);
    let commands = harness.intent(Intent::Gifs(GifIntent::Retry));
    assert_eq!(cursors(&commands), [None], "first page again");
    answer(&mut harness, asked(&commands)[0].0, vec![gif("b")], None);
    assert_eq!(shown(&harness), ["chat b"]);
}

/// F221: a search without a word of two characters asks nothing.
#[test]
fn a_too_short_search_asks_nothing() {
    let mut harness = opened(Role::Member);
    let ticket = gif_tab(&mut harness);
    answer(&mut harness, ticket, vec![gif("a")], None);
    let commands = harness.intent(Intent::Edit(Field::EmojiSearch, "c".into()));
    assert!(asked(&commands).is_empty());
    let body = picker(&harness).gifs.unwrap().list.body;
    assert!(matches!(body, GifListBody::Empty(_)));
}

/// The link says "connected" just after the session it synchronized: a
/// picker opened in between (here on the "GIF" tab) stays open.
#[test]
fn the_connected_status_after_the_welcome_keeps_the_picker() {
    let mut harness = opened(Role::Member);
    harness.event(SERVER, ServerEventKind::Synchronized);
    gif_tab(&mut harness);
    let connected = ServerEventKind::Status(ConnectionStatus::Connected);
    harness.event(SERVER, connected);
    assert!(picker(&harness).gifs.is_some());
}
