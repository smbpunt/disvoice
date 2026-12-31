//! Pictures of the thread and the image viewer (F240 to F242, F246,
//! F247), in the model: the box a thumbnail reserves, thumbnails fetched
//! once near the visible zone, one GIF animated at a time, the viewer and
//! its arrows, files removed, `history_reset`, excerpts of a message
//! without text.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    Attachment, ChannelFormatting, ChatMessage, FileId, FileKind, FileName, FileSize, History,
    HistoryState, ImageFormat, MessageBody, PinnedMessages, PixelSize, ServerMessage, TextContent,
};

use super::pins::{SERVER, chat, opened};
use super::{ANNONCES, BOB, Harness, channel, message, message_id, welcome};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent, PictureIntent, ViewerStep};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::downloads::SaveMode;
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::{
    ImageViewerView, MessageView, PictureMotion, PictureView, ThumbnailView, WholeView,
};
use crate::files::picture_id::PictureId;
use crate::i18n::TransferWhy;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};
use crate::state::ServerState;

pub(super) fn file_id(value: u64) -> FileId {
    FileId::new(value).unwrap_or_else(|error| panic!("{error}"))
}

pub(super) fn image(id: u64, (width, height): (u64, u64), format: ImageFormat) -> Attachment {
    let pixels = |value| PixelSize::new(value).unwrap_or_else(|error| panic!("{error}"));
    Attachment {
        id: file_id(id),
        name: FileName::new(format!("photo{id}.png")).unwrap_or_else(|error| panic!("{error}")),
        size: FileSize::new(4096).unwrap_or_else(|error| panic!("{error}")),
        kind: FileKind::Image {
            format,
            width: pixels(width),
            height: pixels(height),
        },
    }
}

pub(super) fn plain(id: u64) -> Attachment {
    Attachment {
        id: file_id(id),
        name: FileName::new("notes.pdf").unwrap_or_else(|error| panic!("{error}")),
        size: FileSize::new(2048).unwrap_or_else(|error| panic!("{error}")),
        kind: FileKind::File,
    }
}

/// Message `id` from bob in "annonces" with these files and this text.
pub(super) fn with_files(id: u64, text: Option<&str>, files: Vec<Attachment>) -> ChatMessage {
    let body = text.map(|text| MessageBody::new(text).unwrap_or_else(|error| panic!("{error}")));
    let mut sent = message(id, ANNONCES, BOB);
    sent.content = TextContent::new(body, files)
        .unwrap_or_else(|error| panic!("{error}"))
        .into();
    sent
}

/// A thread whose message 201 holds a photo, a GIF, a PDF and a photo.
pub(super) fn thread() -> Harness {
    let mut harness = opened(Role::Member);
    let files = vec![
        image(1, (2560, 1600), ImageFormat::Jpeg),
        image(2, (400, 300), ImageFormat::Gif),
        plain(3),
        image(4, (1, 32_767), ImageFormat::Png),
    ];
    let posted = with_files(201, None, files);
    harness.message(SERVER, ServerMessage::MessageCreated { message: posted });
    harness
}

pub(super) fn shown(harness: &Harness, id: u64) -> MessageView {
    chat(harness)
        .messages
        .iter()
        .find(|shown| shown.id == message_id(id))
        .cloned()
        .unwrap_or_else(|| panic!("message {id} shown"))
}

pub(super) fn pictures(harness: &Harness) -> Vec<PictureView> {
    shown(harness, 201).attachments.pictures
}

pub(super) fn viewer(harness: &Harness) -> Option<ImageViewerView> {
    chat(harness).viewer
}

pub(super) fn picture(intent: PictureIntent) -> Intent {
    Intent::Files(FilesIntent::Pictures(intent))
}

/// The thread drew these attached images.
fn near_files(files: &[u64]) -> Intent {
    let near = files.iter().map(|file| file_id(*file).into()).collect();
    picture(PictureIntent::Near(near))
}

/// Number of an attached file; 0 for a picture of a preview.
pub(super) fn number(picture: &PictureId) -> u64 {
    picture.file().map_or(0, FileId::get)
}

pub(super) fn fetches(commands: &[Command]) -> Vec<(u64, FetchPart)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Fetch(order) => Some((number(&order.picture), order.part)),
            _ => None,
        })
        .collect()
}

pub(super) fn cancels(commands: &[Command]) -> Vec<(u64, FetchPart)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::CancelFetch { picture, part, .. } => Some((number(picture), *part)),
            _ => None,
        })
        .collect()
}

pub(super) fn arrived(harness: &mut Harness, file: u64, part: FetchPart, bytes: &[u8]) {
    let event = TransferEvent::Fetched {
        place: (SERVER, channel(ANNONCES)),
        picture: file_id(file).into(),
        part,
        bytes: Arc::from(bytes),
    };
    harness.model.transfer_event(event, &harness.states);
}

/// F240: images in their order, each in a box of at most 400 on its
/// longest side computed from bounded dimensions; other files as cards.
#[test]
fn a_thumbnail_reserves_a_bounded_box_and_other_files_are_cards() {
    let harness = thread();
    let shown = pictures(&harness);
    let boxes: Vec<_> = shown
        .iter()
        .map(|picture| (number(&picture.picture), picture.width, picture.height))
        .collect();
    assert_eq!(boxes, [(1, 400, 250), (2, 400, 300), (4, 40, 400)]);
    assert_eq!(shown[1].motion, PictureMotion::Animated);
    assert!(
        shown
            .iter()
            .all(|picture| picture.thumbnail == ThumbnailView::Waiting)
    );
    let cards = shown_cards(&harness);
    assert_eq!(cards, ["notes.pdf"]);
}

fn shown_cards(harness: &Harness) -> Vec<String> {
    shown(harness, 201)
        .attachments
        .cards
        .iter()
        .map(|card| card.name.clone())
        .collect()
}

/// F240: a thumbnail is fetched once, when the thread says it is near
/// the visible zone; a plain file or an unknown one is never fetched.
#[test]
fn thumbnails_near_the_visible_zone_are_fetched_once() {
    let mut harness = thread();
    let near = near_files(&[1, 3, 99]);
    assert_eq!(
        fetches(&harness.intent(near.clone())),
        [(1, FetchPart::Thumbnail)]
    );
    assert!(fetches(&harness.intent(near)).is_empty());
    arrived(&mut harness, 1, FetchPart::Thumbnail, b"jpeg");
    assert_eq!(
        pictures(&harness)[0].thumbnail,
        ThumbnailView::Ready(Arc::from(&b"jpeg"[..]))
    );
}

/// The page holding message 201 with its files, as the server sends it
/// after a reset or a new session.
fn page_with_files() -> ServerMessage {
    let files = vec![
        image(1, (2560, 1600), ImageFormat::Jpeg),
        image(2, (400, 300), ImageFormat::Gif),
        plain(3),
        image(4, (1, 32_767), ImageFormat::Png),
    ];
    ServerMessage::History(History {
        channel_id: channel(ANNONCES),
        messages: vec![with_files(201, None, files)],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    })
}

/// A failed thumbnail (a `401` ended the session) is not asked for again
/// in that session. With the next one (state recreated, thread reloaded)
/// the thumbnails near the visible zone are asked again as soon as their
/// messages are back, though the thread draws the same ones.
#[test]
fn a_failed_thumbnail_is_not_retried_before_the_next_session() {
    let mut harness = thread();
    let near = near_files(&[1]);
    harness.intent(near.clone());
    let failed = TransferEvent::FetchFailed {
        place: (SERVER, channel(ANNONCES)),
        picture: file_id(1).into(),
        part: FetchPart::Thumbnail,
        why: TransferWhy::Lost,
    };
    harness.model.transfer_event(failed, &harness.states);
    assert!(matches!(
        pictures(&harness)[0].thumbnail,
        ThumbnailView::Missing(_)
    ));
    assert!(fetches(&harness.intent(near.clone())).is_empty());
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    assert!(fetches(&harness.event(SERVER, ServerEventKind::Status(cut))).is_empty());
    // Online again, the old messages still there: asked with the new
    // session.
    let online = harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    assert_eq!(fetches(&online), [(1, FetchPart::Thumbnail)]);
    // The state recreated empties the thread: that fetch is cancelled...
    harness.states.servers.insert(
        SERVER,
        ServerState::from_welcome(&welcome("Un", Role::Member)),
    );
    let synchronized = harness.event(SERVER, ServerEventKind::Synchronized);
    assert_eq!(cancels(&synchronized), [(1, FetchPart::Thumbnail)]);
    assert!(fetches(&synchronized).is_empty(), "nothing loaded yet");
    // ...and asked again once the page is back, with no new `Near`.
    let reloaded = harness.message(SERVER, page_with_files());
    assert_eq!(fetches(&reloaded), [(1, FetchPart::Thumbnail)]);
    assert!(fetches(&harness.intent(near)).is_empty(), "asked once");
}

/// F242: the viewer opens on the image clicked, its arrows follow the
/// images of the message in their order (the card is not one), Esc
/// closes it and drops the image.
#[test]
fn the_viewer_follows_the_images_of_the_message_in_order() {
    let mut harness = thread();
    let open = pictures(&harness)[1].open.clone();
    assert_eq!(fetches(&harness.intent(open)), [(2, FetchPart::Whole)]);
    let shown = viewer(&harness).unwrap_or_else(|| panic!("viewer open"));
    assert_eq!(
        (number(&shown.shown), shown.position.as_deref()),
        (2, Some("2 / 3"))
    );
    assert!(matches!(shown.picture, WholeView::Loading(_)));
    let next = shown.next.unwrap_or_else(|| panic!("an image after"));
    let stepped = harness.intent(next);
    assert_eq!(cancels(&stepped), [(2, FetchPart::Whole)]);
    // 1×32,767 is beyond what the viewer decodes (8,192 a side): not
    // fetched, and the viewer says why.
    assert!(fetches(&stepped).is_empty());
    let shown = viewer(&harness).unwrap_or_else(|| panic!("viewer open"));
    assert_eq!(
        shown.picture,
        WholeView::Unavailable(
            "Image trop grande pour être affichée ici : « Enregistrer sous… » reste possible"
                .to_owned()
        )
    );
    assert_eq!(shown.next, None, "no wrap");
    harness.intent(picture(PictureIntent::Step(ViewerStep::Previous)));
    harness.intent(picture(PictureIntent::Step(ViewerStep::Previous)));
    assert_eq!(
        viewer(&harness).map(|shown| shown.shown),
        Some(file_id(1).into())
    );
    let closed = harness.intent(Intent::Cancel);
    assert_eq!(cancels(&closed), [(1, FetchPart::Whole)]);
    assert_eq!(viewer(&harness), None);
    assert!(harness.model.files.pictures.viewer.is_none());
}

/// F242: "Save as" downloads the image to the chosen path, as it is
/// (replacing a file there: the dialog asked), even once the viewer
/// closed; after a failure the bar offers nothing that does not work.
#[test]
fn save_as_downloads_the_image_shown_to_the_chosen_path() {
    let mut harness = thread();
    harness.intent(pictures(&harness)[0].open.clone());
    let save = |name: &str| {
        picture(PictureIntent::SaveAs {
            server: SERVER,
            channel: channel(ANNONCES),
            file: file_id(1),
            path: PathBuf::from("/tmp/chosen").join(name),
        })
    };
    let commands = harness.intent(save("vacances.jpg"));
    let [Command::Download(order)] = commands.as_slice() else {
        panic!("download expected: {commands:?}");
    };
    assert_eq!(
        (order.folder.clone(), order.name.as_str(), order.file),
        (PathBuf::from("/tmp/chosen"), "vacances.jpg", file_id(1))
    );
    assert_eq!(order.mode, SaveMode::Replace);
    let saving = |shown: ImageViewerView| shown.file.and_then(|file| file.saving);
    assert!(viewer(&harness).and_then(saving).is_some());
    let failed = TransferEvent::DownloadFailed {
        server: SERVER,
        file: file_id(1),
        why: TransferWhy::Lost,
    };
    harness.model.transfer_event(failed, &harness.states);
    assert!(viewer(&harness).and_then(saving).is_none());
    harness.intent(Intent::Cancel);
    let commands = harness.intent(save("autre.jpg"));
    assert!(
        matches!(commands.as_slice(), [Command::Download(order)] if order.name == "autre.jpg"),
        "saved after the viewer closed: {commands:?}"
    );
}

/// F247: a file removed by `message_edited` disappears from the thread;
/// the viewer open on it closes.
#[test]
fn a_file_removed_by_an_edit_disappears_and_closes_the_viewer() {
    let mut harness = thread();
    harness.intent(near_files(&[1, 4]));
    arrived(&mut harness, 4, FetchPart::Thumbnail, b"png");
    harness.intent(pictures(&harness)[1].open.clone());
    let edited = with_files(201, None, vec![image(1, (2560, 1600), ImageFormat::Jpeg)]);
    let commands = harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    assert_eq!(cancels(&commands), [(2, FetchPart::Whole)]);
    let files: Vec<_> = pictures(&harness)
        .iter()
        .map(|shown| number(&shown.picture))
        .collect();
    assert_eq!(files, [1]);
    assert!(shown_cards(&harness).is_empty());
    assert_eq!(viewer(&harness), None);
    assert_eq!(harness.model.files.pictures.thumbnails.kept_bytes(), 0);
}

/// `history_reset`: the displayed thread is emptied and its latest
/// messages requested again; the viewer closes with them.
#[test]
fn history_reset_reloads_the_displayed_thread() {
    let mut harness = thread();
    harness.intent(near_files(&[1, 4]));
    arrived(&mut harness, 1, FetchPart::Thumbnail, b"png");
    harness.intent(pictures(&harness)[0].open.clone());
    let reset = ServerMessage::HistoryReset {
        channel_id: channel(ANNONCES),
    };
    let commands = harness.message(SERVER, reset);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::FetchHistory { anchor, .. } if *anchor == disvoice_protocol::HistoryAnchor::Latest
    )));
    assert!(chat(&harness).messages.is_empty());
    assert_eq!(viewer(&harness), None);
    // The page back: the pictures the thread draws are asked again, with
    // no new `Near` (the drawn set did not change).
    let reloaded = harness.message(SERVER, page_with_files());
    assert_eq!(
        fetches(&reloaded),
        [(1, FetchPart::Thumbnail), (4, FetchPart::Thumbnail)]
    );
}

/// F246: a channel without formatting shows its pictures and cards.
#[test]
fn a_channel_without_formatting_still_shows_its_pictures() {
    let mut harness = thread();
    let state = harness.states.servers.get(&SERVER).expect("server");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        info.formatting = ChannelFormatting::Disabled;
    }
    let layout = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    harness.message(SERVER, layout);
    assert_eq!(pictures(&harness).len(), 3);
    assert_eq!(shown_cards(&harness), ["notes.pdf"]);
}
