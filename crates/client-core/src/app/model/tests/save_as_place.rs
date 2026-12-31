//! F242: "Save as" finds its picture in the thread the dialog was opened
//! for. The system's dialog is not modal: another thread or server may be
//! displayed when it answers.

use std::path::PathBuf;

use crate::state::Role;
use disvoice_protocol::ServerMessage;

use super::pictures::{file_id, picture, pictures, thread, with_files};
use super::pins::SERVER;
use super::{ANNONCES, DISCUSSION, channel};
use crate::app::command::Command;
use crate::app::intent::{Intent, PictureIntent};
use crate::servers::ServerId;

fn save_photo() -> Intent {
    picture(PictureIntent::SaveAs {
        server: SERVER,
        channel: channel(ANNONCES),
        file: file_id(1),
        path: PathBuf::from("/tmp/chosen/vacances.jpg"),
    })
}

/// Another channel displayed when the dialog answers: the photo of
/// "annonces" is saved all the same.
#[test]
fn save_as_answered_in_another_channel_saves_the_picture() {
    let mut harness = thread();
    harness.intent(pictures(&harness)[0].open.clone());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let commands = harness.intent(save_photo());
    let [Command::Download(order)] = commands.as_slice() else {
        panic!("download expected: {commands:?}");
    };
    assert_eq!((order.server, order.file), (SERVER, file_id(1)));
    assert_eq!(order.name, "vacances.jpg");
}

/// Another server displayed, whose thread holds a file of the same
/// number: the photo of the first server is saved, never that file.
#[test]
fn save_as_answered_on_another_server_saves_the_picture_of_the_first() {
    let mut harness = thread();
    harness.intent(pictures(&harness)[0].open.clone());
    harness.connect_in_background(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    let other = with_files(301, Some("autre"), vec![super::pictures::plain(1)]);
    harness.message(
        ServerId(2),
        ServerMessage::MessageCreated { message: other },
    );
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
    let commands = harness.intent(save_photo());
    let [Command::Download(order)] = commands.as_slice() else {
        panic!("download expected: {commands:?}");
    };
    assert_eq!((order.server, order.file), (SERVER, file_id(1)));
    assert_eq!(order.size, 4096, "the photo of the first server");
}
