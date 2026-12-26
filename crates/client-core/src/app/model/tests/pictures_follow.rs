//! Pictures that follow their messages (F240, F241, F247): one file in
//! several messages, a message deleted, a thread without a picture.

use disvoice_protocol::{ImageFormat, Role, ServerMessage};

use super::pictures::{
    arrived, cancels, fetches, file_id, image, picture, pictures, shown, thread, with_files,
};
use super::pins::{SERVER, opened};
use super::{ANNONCES, Harness, channel, message_id};
use crate::app::command::Command;
use crate::app::intent::{Intent, PictureIntent};
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::ThumbnailView;

fn near(files: &[u64]) -> Intent {
    picture(PictureIntent::Near(
        files.iter().map(|file| file_id(*file).into()).collect(),
    ))
}

fn delete(harness: &mut Harness, id: u64) -> Vec<Command> {
    let deleted = ServerMessage::MessageDeleted {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    };
    harness.message(SERVER, deleted)
}

/// A file in two messages stays while one of them does, and leaves with the
/// last: its thumbnail dropped, its GIF stopped.
#[test]
fn a_file_of_two_messages_leaves_with_the_last_one() {
    let mut harness = thread();
    let again = with_files(202, None, vec![image(2, (400, 300), ImageFormat::Gif)]);
    harness.message(SERVER, ServerMessage::MessageCreated { message: again });
    let asked = harness.intent(near(&[2]));
    assert_eq!(
        fetches(&asked),
        [(2, FetchPart::Whole), (2, FetchPart::Thumbnail)],
        "each once"
    );
    arrived(&mut harness, 2, FetchPart::Thumbnail, b"jpeg");
    let commands = delete(&mut harness, 201);
    assert!(cancels(&commands).is_empty() && fetches(&commands).is_empty());
    let left = shown(&harness, 202).attachments.pictures;
    assert!(matches!(left[0].thumbnail, ThumbnailView::Ready(_)));
    assert_eq!(
        cancels(&delete(&mut harness, 202)),
        [(2, FetchPart::Whole)],
        "still on its way"
    );
    let pictures = &harness.model.files.pictures;
    assert!(pictures.playing.is_empty());
    assert_eq!(pictures.thumbnails.kept_bytes(), 0);
}

/// F247: the pictures of a deleted message are no longer fetched, those of
/// the others are untouched.
#[test]
fn a_deleted_message_takes_its_pictures_away() {
    let mut harness = thread();
    let other = with_files(202, None, vec![image(7, (400, 300), ImageFormat::Png)]);
    harness.message(SERVER, ServerMessage::MessageCreated { message: other });
    harness.intent(near(&[1, 4, 7]));
    let mut stopped = cancels(&delete(&mut harness, 201));
    stopped.sort_unstable_by_key(|(file, _)| *file);
    assert_eq!(
        stopped,
        [(1, FetchPart::Thumbnail), (4, FetchPart::Thumbnail)]
    );
    arrived(&mut harness, 7, FetchPart::Thumbnail, b"png");
    let left = shown(&harness, 202).attachments.pictures;
    assert!(matches!(left[0].thumbnail, ThumbnailView::Ready(_)));
}

/// A thread without a picture asks for nothing, and its first picture is
/// fetched as soon as the thread draws it.
#[test]
fn the_first_picture_of_a_thread_without_any_is_fetched() {
    let mut harness = opened(Role::Member);
    assert!(fetches(&harness.intent(near(&[]))).is_empty());
    let files = vec![image(1, (400, 300), ImageFormat::Png)];
    let first = with_files(201, None, files);
    let commands = harness.message(SERVER, ServerMessage::MessageCreated { message: first });
    assert!(fetches(&commands).is_empty(), "not drawn yet");
    assert_eq!(
        fetches(&harness.intent(near(&[1]))),
        [(1, FetchPart::Thumbnail)]
    );
    assert_eq!(pictures(&harness).len(), 1);
}
