//! The life of a small server, kept in the frozen databases: the same content
//! for each version, so that the same test reads them all.

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;

use disvoice_protocol::{
    BanDuration, ChannelId, ChatMessage, ClientMessage, DirectRequest, HistoryAnchor, LinkHandle,
    LinkSite, MessageBody, MessageContent, MessageReaction, OutgoingContent, PinState, ProfileLink,
    ProfileLinks, ProfileRequest, Reply, ServerMessage, Tagline, Timestamp, UploadIds,
};
use disvoice_server::{ManualClock, RunningServer, ServerOptions};

use crate::common::roles::grant;
use crate::common::{Client, config_with_admin, options};
use crate::direct_common::{direct_with, group_with};
use crate::files_common::Session;
use crate::frozen_common::someone;
use crate::mirror_common::Paths;
use crate::reaction_common::react;

/// When all of it happens, 20 January 2027; the clock of the servers that read
/// it stays there, or its old messages would be erased one day.
const DAY: Timestamp = Timestamp(1_800_403_200_000);

/// The admin, a member, and someone banned.
pub fn people() -> [Client; 3] {
    [someone(1), someone(2), someone(3)]
}

/// The annotated file as the frozen databases have it: with the direct messages
/// on, to read them.
pub fn with_direct(text: &str) -> String {
    let (before, direct) = text.split_once("[direct_messages]").unwrap();
    let direct = direct.replacen("= false", "= true", 2);
    format!("{before}[direct_messages]{direct}")
}

/// Starts on a file, in the day of the frozen databases.
pub async fn start_on_file(paths: &Paths) -> RunningServer {
    let options = ServerOptions::mirrored(paths.file.clone(), paths.data.clone());
    start(options).await
}

/// Starts on a database alone: it says everything but the network.
pub async fn start_on_base(data: &Path) -> RunningServer {
    start(options(config_with_admin(&someone(1), ""), data)).await
}

async fn start(options: ServerOptions) -> RunningServer {
    let options = ServerOptions {
        clock: Arc::new(ManualClock::new(DAY)),
        ..options
    };
    disvoice_server::start(options).await.expect("server start")
}

/// Everything that the three do.
pub async fn live(server: &RunningServer) {
    let address = server.local_addr();
    let [admin, member, banned] = people();
    let mut camille = Session::open(address, &admin, "camille").await;
    let mut sacha = Session::open(address, &member, "sacha").await;
    let alex = Session::open(address, &banned, "alex").await;
    let roles = camille.server.roles.list.as_slice().iter();
    let mut named = roles.filter(|role| role.name.as_str() == "Habitués");
    let role = named.next().unwrap().id.get();
    done(&mut camille, grant(sacha.user_id, role)).await;

    let channel = camille.channel("entrée");
    let first = camille.send(channel, Some("Bonjour !"), &[]).await.unwrap();
    let body = MessageBody::new("@camille, ça va ?").unwrap();
    let answer = ClientMessage::SendMessage {
        channel_id: channel,
        content: OutgoingContent::new(Some(body), UploadIds::new(Vec::new()).unwrap()).unwrap(),
        reply_to: Some(first.id),
    };
    done(&mut sacha, answer).await;
    let text = "Très bien, merci.";
    let edited = camille.send(channel, Some("Tres bien"), &[]).await.unwrap();
    camille.edit(edited.id, Some(text), &[]).await.unwrap();
    let message_id = first.id;
    done(&mut sacha, react(message_id, "👍")).await;
    done(&mut camille, react(message_id, "👍")).await;
    done(&mut camille, ClientMessage::PinMessage { message_id }).await;
    let upload = camille
        .upload(address, channel, "notes.txt", b"lait, pain")
        .await;
    let last = camille.send(channel, None, &[upload]).await.unwrap();

    let tagline = Some(Tagline::new("de retour lundi").unwrap());
    let tagline = ProfileRequest::SetTagline { tagline };
    done(&mut sacha, ClientMessage::Profile(tagline)).await;
    let links = vec![ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new("sacha-exemple").unwrap(),
    }];
    let links = ProfileLinks::new(links).unwrap();
    let links = ProfileRequest::SetLinks { links };
    done(&mut sacha, ClientMessage::Profile(links)).await;
    let read = ClientMessage::MarkRead {
        channel_id: channel,
        message_id: last.id,
    };
    done(&mut sacha, read).await;

    let direct = direct_with(&mut sacha, camille.user_id).await;
    sacha.send(direct, Some("entre nous"), &[]).await.unwrap();
    group_with(&mut camille, &[sacha.user_id, alex.user_id]).await;
    let user_id = alex.user_id;
    let block = ClientMessage::Direct(DirectRequest::BlockUser { user_id });
    done(&mut sacha, block).await;
    let ban = ClientMessage::Ban {
        user_id,
        duration: BanDuration::Permanent,
    };
    done(&mut camille, ban).await;
}

async fn done(session: &mut Session, request: ClientMessage) {
    let (answer, _) = session.ask(request.clone()).await;
    assert_eq!(answer, Ok(()), "{request:?}");
}

/// Messages of a place, each in one line, then the reactions.
pub async fn told(session: &mut Session, channel_id: ChannelId) -> Vec<String> {
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    assert_eq!(session.ask(request).await.0, Ok(()));
    let page = session
        .wait_for(|message| matches!(message, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(page) = page else {
        unreachable!()
    };
    let messages = page.messages.iter().map(line);
    let reactions = page.reactions.iter().map(|reaction: &MessageReaction| {
        format!("{} {}", reaction.emoji.as_str(), reaction.count.0)
    });
    messages.chain(reactions).collect()
}

fn line(message: &ChatMessage) -> String {
    let MessageContent::Text(content) = &message.content else {
        panic!("text expected: {message:?}");
    };
    let mut line = format!("{}:", message.author_nickname.as_str());
    if let Some(body) = content.body() {
        line += &format!(" {}", body.as_str());
    }
    for file in content.attachments() {
        line += &format!(" [{}, {} bytes]", file.name.as_str(), file.size.get());
    }
    if let Some(Reply::Available {
        author_nickname, ..
    }) = &message.reply
    {
        line += &format!(" (to {})", author_nickname.as_str());
    }
    if message.edited_at.is_some() {
        line += " (edited)";
    }
    if message.pin == PinState::Pinned {
        line += " (pinned)";
    }
    line
}
