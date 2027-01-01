//! « Écrire » and « Réagir » on every path that writes (F605, X199), against a
//! real server: a message, a reply, an editing, a file, a GIF, `@tous`, what is
//! launched from the chat. What one takes back stays possible.

mod common;
mod direct_common;
mod files_common;
mod gifs_common;
mod play_common;
mod raw_common;
mod youtube_common;

use common::settings::{Whom, allow, set, set_in};
use direct_common::direct_with;
use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, Emoji, ErrorCode, MessageBody, MessageId,
    OutgoingContent, PlaybackTarget, SettingsScope,
};
use files_common::{Session, file};
use gifs_common::{gif_bytes, gif_named, import, send_gif};
use play_common::{Bench, Refused, launch, video};

fn send(channel_id: ChannelId, text: &str, reply_to: Option<MessageId>) -> ClientMessage {
    let content = OutgoingContent::text(MessageBody::new(text).unwrap());
    ClientMessage::SendMessage {
        channel_id,
        content,
        reply_to,
    }
}

fn thumb() -> Emoji {
    Emoji::new("👍").unwrap()
}

fn react(message_id: MessageId) -> ClientMessage {
    let emoji = thumb();
    ClientMessage::AddReaction { message_id, emoji }
}

async fn done(session: &mut Session, request: ClientMessage) {
    let answer = session.ask(request.clone()).await.0;
    assert_eq!(answer, Ok(()), "{request:?}");
}

/// What alice wrote in « général » before, and a GIF of the library.
struct Written {
    own: MessageId,
    /// Of the admin.
    other: MessageId,
    upload: disvoice_protocol::UploadId,
    gif: disvoice_protocol::GifId,
}

/// Each path that writes in this channel, and what it is answered.
async fn paths(
    bench: &Bench,
    alice: &mut Session,
    (place, written): (ChannelId, &Written),
) -> Vec<(&'static str, Result<(), ErrorCode>)> {
    let mut all = Vec::new();
    for (path, text, reply_to) in [
        ("send", "bonjour", None),
        ("reply", "oui", Some(written.other)),
        ("@tous", "@tous ici", None),
    ] {
        let answer = alice.ask(send(place, text, reply_to)).await.0;
        all.push((path, answer));
    }
    let edited = alice.edit(written.own, Some("autrement"), &[]).await;
    all.push(("edit", edited.map(|_| ())));
    let begun = alice.begin(place, file("b.txt", 1)).await;
    all.push(("begin_upload", begun.map(|_| ())));
    let attached = alice.send(place, None, &[written.upload]).await;
    all.push(("file", attached.map(|_| ())));
    let gif = send_gif(alice, place, written.gif.clone(), None).await;
    all.push(("gif", gif.map(|_| ())));
    bench.clock.advance_seconds(60);
    let video_id = bench.youtube.video("un titre");
    let request = video(place, PlaybackTarget::Video { video_id });
    let launched = launch(alice, request).await.0;
    let launched = launched.map(|_| ()).map_err(|refused| match refused {
        Refused::Error(error) => error,
        Refused::Failed(reason) => panic!("{reason:?}"),
    });
    all.push(("!", launched));
    all
}

/// F605: without « Écrire », every path is refused, reading, reacting, deleting
/// and launching elsewhere are not; with it again, every path is open.
#[tokio::test]
async fn every_path_that_writes_needs_the_right() {
    let mut bench = Bench::start().await;
    let address = bench.server.local_addr();
    let (general, salon) = (bench.channel("général"), bench.channel("salon"));
    let imported = import(&mut bench.root, address, "chat", &gif_bytes("chat")).await;
    imported.unwrap();
    let mut alice = bench.seated("alice", salon).await;
    let sent = async |session: &mut Session, text| {
        let sent = session.send(general, Some(text), &[]).await;
        sent.unwrap().id
    };
    let written = Written {
        own: sent(&mut alice, "de moi").await,
        other: sent(&mut bench.root, "de l'admin").await,
        upload: alice.upload(address, general, "a.txt", b"a").await,
        gif: gif_named(&mut alice, "chat").await,
    };
    done(&mut alice, react(written.own)).await;
    let write = |whom| set_in(general, allow(ChannelAction::Write, whom));

    done(&mut bench.root, write(Whom::Admins)).await;
    for (path, answer) in paths(&bench, &mut alice, (general, &written)).await {
        assert_eq!(answer, Err(ErrorCode::Forbidden), "{path}");
    }
    done(&mut alice, react(written.other)).await;
    let message_id = written.own;
    let emoji = thumb();
    let unreact = ClientMessage::RemoveReaction { message_id, emoji };
    done(&mut alice, unreact).await;
    // The voice channel has a chat of its own, where she writes.
    assert!(alice.send(salon, Some("ici"), &[]).await.is_ok());

    done(&mut bench.root, write(Whom::Everyone)).await;
    for (path, answer) in paths(&bench, &mut alice, (general, &written)).await {
        assert_eq!(answer, Ok(()), "{path}");
    }
    done(&mut bench.root, write(Whom::Admins)).await;
    done(&mut alice, ClientMessage::DeleteMessage { message_id }).await;
    bench.server.shutdown().await;
}

/// F605: « Réagir » is apart: lost, one writes, and takes one's reactions back.
#[tokio::test]
async fn reacting_has_its_own_right() {
    let mut bench = Bench::start().await;
    let general = bench.channel("général");
    let mut alice = bench.member("alice").await;
    let sent = bench.root.send(general, Some("de l'admin"), &[]).await;
    let message_id = sent.unwrap().id;
    done(&mut alice, react(message_id)).await;
    let closed = set_in(general, allow(ChannelAction::React, Whom::Admins));
    done(&mut bench.root, closed).await;
    let refused = alice.ask(react(message_id)).await.0;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let emoji = thumb();
    let unreact = ClientMessage::RemoveReaction { message_id, emoji };
    done(&mut alice, unreact).await;
    assert!(alice.send(general, Some("quand même"), &[]).await.is_ok());
    bench.server.shutdown().await;
}

/// F316: the lists of the channels say nothing of the conversations.
#[tokio::test]
async fn a_conversation_takes_everything_whatever_the_lists_say() {
    let mut bench = Bench::start().await;
    let address = bench.server.local_addr();
    let mut alice = bench.member("alice").await;
    let bob = bench.member("bob").await;
    let direct = direct_with(&mut alice, bob.user_id).await;
    let upload = alice.begin(direct, file("a.txt", 1)).await.unwrap();
    for action in [
        ChannelAction::Write,
        ChannelAction::React,
        ChannelAction::SendFiles,
    ] {
        let closed = set(SettingsScope::Server, allow(action, Whom::Admins));
        done(&mut bench.root, closed).await;
    }
    let sent = alice.send(direct, Some("bonjour"), &[]).await.unwrap();
    done(&mut alice, react(sent.id)).await;
    // Begun before, its reception was not cut either.
    let path = format!("/uploads/{upload}");
    let put = files_common::put(address, Some(&alice.token), &path, b"a").await;
    assert_eq!(put.status, 204);
    assert!(alice.send(direct, None, &[upload]).await.is_ok());
    bench.server.shutdown().await;
}
