//! GIFs of the thread that stopped playing (F241, F273): seen again, they
//! play without a new request, while the reserve holds them; they leave it
//! with their message and with the thread.

use disvoice_protocol::{ImageFormat, MessageId, ServerMessage};

use super::pictures::{
    arrived, fetches, file_id, image, picture, pictures, shown, thread, with_files,
};
use super::pins::SERVER;
use super::{ANNONCES, DISCUSSION, Harness, channel, message_id};
use crate::app::intent::{Field, GifIntent, Intent, PictureIntent, ReactIntent};
use crate::app::model::transfers::pictures::FetchPart;

const MIB: usize = 1024 * 1024;

/// The whole GIFs asked for once the thread drew `files`.
fn asked(harness: &mut Harness, files: &[u64]) -> Vec<u64> {
    let near = files.iter().map(|file| file_id(*file).into()).collect();
    whole(&harness.intent(picture(PictureIntent::Near(near))))
}

fn whole(commands: &[crate::app::command::Command]) -> Vec<u64> {
    fetches(commands)
        .into_iter()
        .filter(|(_, part)| *part == FetchPart::Whole)
        .map(|(file, _)| file)
        .collect()
}

fn reserved(harness: &Harness) -> usize {
    harness.model.files.pictures.reserve.bytes()
}

/// GIF 2 of the thread, received whole then scrolled away.
fn seen() -> Harness {
    let mut harness = thread();
    assert_eq!(asked(&mut harness, &[2]), [2]);
    arrived(&mut harness, 2, FetchPart::Whole, b"GIF89a");
    assert!(asked(&mut harness, &[1]).is_empty());
    assert_eq!(pictures(&harness)[1].animation, None, "stopped");
    assert_eq!(reserved(&harness), 6);
    harness
}

fn plays(harness: &Harness) -> bool {
    pictures(harness)[1].animation.is_some()
}

#[test]
fn a_gif_seen_again_plays_without_a_request() {
    let mut harness = seen();
    assert!(asked(&mut harness, &[2]).is_empty());
    assert!(plays(&harness));
    assert_eq!(reserved(&harness), 0, "its bytes are not held twice");
}

/// The viewer or the "GIF" tab stops the GIFs of the thread: closed, they
/// play again without a request.
#[test]
fn a_gif_stopped_by_the_viewer_or_the_tab_plays_again_without_a_request() {
    let mut harness = seen();
    asked(&mut harness, &[1, 2]);
    harness.intent(pictures(&harness)[0].open.clone());
    assert!(!plays(&harness));
    let closed = harness.intent(picture(PictureIntent::Close));
    assert!(whole(&closed).is_empty());
    assert!(plays(&harness));

    harness.intent(Intent::React(ReactIntent::OpenForDraft));
    harness.intent(Intent::Gifs(GifIntent::ShowTab));
    assert!(!plays(&harness));
    harness.intent(Intent::React(ReactIntent::ClosePicker));
    // It starts at the next wake-up, here one that keeps the messages of
    // the last screen: they are drawn again all the same (checked by the
    // harness).
    let typed = harness.intent(Intent::Edit(Field::Composer, "a".into()));
    assert!(whole(&typed).is_empty());
    assert!(plays(&harness));
}

/// Three GIFs of 6 MiB for 16: the first that stopped is asked for again,
/// the two others are not.
#[test]
fn beyond_the_reserve_the_first_stopped_is_asked_again() {
    let mut harness = thread();
    let files = (5..=7)
        .map(|id| image(id, (400, 300), ImageFormat::Gif))
        .collect();
    let posted = with_files(202, None, files);
    harness.message(SERVER, ServerMessage::MessageCreated { message: posted });
    for file in 5..=7 {
        assert_eq!(asked(&mut harness, &[file]), [file]);
        arrived(&mut harness, file, FetchPart::Whole, &vec![0; 6 * MIB]);
    }
    asked(&mut harness, &[1]);
    assert_eq!(reserved(&harness), 12 * MIB);
    assert_eq!(asked(&mut harness, &[5, 6, 7]), [5]);
}

/// A GIF of the reserve seen again just as others stop is not sent away by
/// them.
#[test]
fn a_gif_seen_again_as_others_stop_is_not_asked_again() {
    let mut harness = thread();
    let files = (5..=7)
        .map(|id| image(id, (400, 300), ImageFormat::Gif))
        .collect();
    let posted = with_files(202, None, files);
    harness.message(SERVER, ServerMessage::MessageCreated { message: posted });
    asked(&mut harness, &[5]);
    arrived(&mut harness, 5, FetchPart::Whole, &vec![0; 5 * MIB]);
    asked(&mut harness, &[6, 7]);
    for file in [6, 7] {
        arrived(&mut harness, file, FetchPart::Whole, &vec![0; 8 * MIB]);
    }
    assert!(asked(&mut harness, &[5]).is_empty());
    assert_eq!(reserved(&harness), 16 * MIB);
}

/// A GIF whose message is deleted, off screen or while it plays, leaves:
/// the same file posted again is asked for again.
#[test]
fn a_deleted_gif_leaves_the_reserve() {
    for drawn in [false, true] {
        let mut harness = seen();
        if drawn {
            asked(&mut harness, &[2]);
        }
        harness.message(SERVER, deleted(201));
        assert_eq!(reserved(&harness), 0, "drawn: {drawn}");
        assert!(asked(&mut harness, &[2]).is_empty(), "nothing to draw");
        let again = with_files(203, None, vec![image(2, (400, 300), ImageFormat::Gif)]);
        let commands = harness.message(SERVER, ServerMessage::MessageCreated { message: again });
        assert_eq!(whole(&commands), [2]);
        let shown = shown(&harness, 203).attachments.pictures;
        assert_eq!(shown[0].animation, None);
    }
}

fn deleted(id: u64) -> ServerMessage {
    let message_id: MessageId = message_id(id);
    ServerMessage::MessageDeleted {
        channel_id: channel(ANNONCES),
        message_id,
    }
}

/// Another channel empties the reserve: back in the first, the GIF is asked
/// for again.
#[test]
fn another_channel_empties_the_reserve() {
    let mut harness = seen();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(reserved(&harness), 0);
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(asked(&mut harness, &[2]), [2]);
}
