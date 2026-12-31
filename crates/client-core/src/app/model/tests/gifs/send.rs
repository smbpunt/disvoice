//! A click on a GIF (F250): `send_gif` as a reply, the strip and the
//! picker kept until the server accepts, one send at a time.

use crate::state::Role;
use disvoice_protocol::{ClientMessage, ErrorCode, FileRequest, SendGif};

use super::super::pins::{SERVER, chat, opened};
use super::super::{ANNONCES, Harness, channel, message_id};
use super::{answer, gif, gif_id, gif_tab, picker};
use crate::app::command::{Command, GifRequest, Purpose};
use crate::app::intent::{GifIntent, Intent, ReplyIntent};
use crate::servers::RequestError;

/// The `send_gif` among the effects, and what it is for.
fn sent(commands: &[Command]) -> Option<(SendGif, GifRequest)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message: ClientMessage::Files(FileRequest::SendGif(send)),
            purpose: Purpose::Gif(why),
            ..
        } => Some((send.clone(), why.clone())),
        _ => None,
    })
}

/// Picker open on the "GIF" tab of a draft replying to message 200, the
/// GIF "a" shown.
fn replying() -> Harness {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(200))));
    let ticket = gif_tab(&mut harness);
    answer(&mut harness, ticket, vec![gif("a")], None);
    harness
}

/// F250: one click sends the GIF as a reply; once the server accepted, the
/// strip goes and the picker closes. A double click sends one GIF.
#[test]
fn a_click_sends_the_gif_as_a_reply() {
    let mut harness = replying();
    let commands = harness.intent(Intent::Gifs(GifIntent::Send(gif_id("a"))));
    let (send, why) = sent(&commands).expect("send_gif");
    assert_eq!(
        send,
        SendGif {
            channel_id: channel(ANNONCES),
            gif_id: gif_id("a"),
            reply_to: Some(message_id(200)),
        }
    );
    let again = harness.intent(Intent::Gifs(GifIntent::Send(gif_id("a"))));
    assert!(sent(&again).is_none(), "one send at a time");
    // Waiting for the server: strip and picker stay.
    assert!(chat(&harness).composer.reply.is_some());
    assert!(picker(&harness).gifs.is_some());
    harness
        .model
        .request_answered(SERVER, Purpose::Gif(why), Ok(()), &harness.states);
    assert!(chat(&harness).composer.reply.is_none());
    assert!(chat(&harness).picker.is_none());
}

/// F250: a refused send is said in the banner; the strip and the picker
/// stay, and the GIF can be sent again.
#[test]
fn a_refused_send_is_said_and_keeps_the_strip() {
    let mut harness = replying();
    let commands = harness.intent(Intent::Gifs(GifIntent::Send(gif_id("a"))));
    let (_, why) = sent(&commands).expect("send_gif");
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    harness
        .model
        .request_answered(SERVER, Purpose::Gif(why), refused, &harness.states);
    let notice = harness.view().said().unwrap_or_default().to_owned();
    assert!(notice.starts_with("GIF non envoyé"), "{notice}");
    assert!(chat(&harness).composer.reply.is_some());
    assert!(picker(&harness).gifs.is_some());
    let again = harness.intent(Intent::Gifs(GifIntent::Send(gif_id("a"))));
    assert!(sent(&again).is_some());
}

/// A GIF no longer in the list is not sent.
#[test]
fn a_gif_outside_the_list_is_not_sent() {
    let mut harness = replying();
    let commands = harness.intent(Intent::Gifs(GifIntent::Send(gif_id("zz"))));
    assert!(sent(&commands).is_none());
}
