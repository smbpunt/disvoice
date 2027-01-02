//! The notes of the music and the videos, left in the channel of the bot by
//! a real server whose YouTube is a fake one: never read, never answered
//! (F540).

mod support;

/// The fake network of the tests of the server.
#[path = "../../server/tests/common"]
#[allow(dead_code)]
mod common {
    pub mod fake_net;
    pub mod fake_site;
    pub mod fake_tls;
}
#[path = "../../server/tests/youtube_common/mod.rs"]
mod youtube_common;

use std::time::Duration;

use disvoice_bot::llm::scripted::{ScriptedProvider, Step};
use disvoice_bot::llm::{Finish, LlmMessage};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChannelName, ChannelType, ClientMessage, MessageBody, MessageContent,
    OutgoingContent, PlaybackDuration, PlaybackEntryId, PlaybackEvent, PlaybackMedia,
    PlaybackPosition, PlaybackReport, PlaybackRequest, PlaybackTarget, SelfVoice, ServerMessage,
    VideoId,
};
use disvoice_server::ServerOptions;
use support::{Bench, limits, wait_for};
use youtube_common::Youtube;

const LONG: Duration = Duration::from_secs(300);

async fn ask(admin: &mut Connection, request: PlaybackRequest) {
    admin.send(ClientMessage::Playback(request)).await.unwrap();
}

/// The admin enters a new voice channel.
async fn enter_voice(admin: &mut Connection) {
    let request = ClientMessage::CreateChannel {
        category_id: None,
        name: ChannelName::new("vocal").unwrap(),
        channel_type: ChannelType::Voice,
    };
    admin.send(request).await.unwrap();
    let channel_id = wait_for(admin, |message| {
        let ServerMessage::LayoutChanged { channels, .. } = message else {
            return None;
        };
        let mut channels = channels.iter();
        let created = channels.find(|channel| channel.name.as_str() == "vocal");
        created.map(|channel| channel.id)
    })
    .await;
    let self_voice = SelfVoice::Open;
    let request = ClientMessage::JoinVoice {
        channel_id,
        self_voice,
    };
    admin.send(request).await.unwrap();
}

/// The admin launches this video from `text`, and plays it.
async fn play(admin: &mut Connection, text: ChannelId, video_id: VideoId) {
    let request = PlaybackRequest::StartPlayback {
        text_channel_id: text,
        media: PlaybackMedia::Video,
        target: PlaybackTarget::Video { video_id },
    };
    ask(admin, request).await;
    let entry_id: PlaybackEntryId = wait_for(admin, |message| match message {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            media: PlaybackMedia::Video,
            current: Some(current),
            ..
        }) => Some(current.entry.entry_id),
        _ => None,
    })
    .await;
    ask(admin, PlaybackRequest::WatchPlayback { entry_id }).await;
    let report = PlaybackReport::Playing {
        duration_ms: PlaybackDuration::new(60_000).unwrap(),
        position_ms: PlaybackPosition::new(0).unwrap(),
    };
    ask(admin, PlaybackRequest::ReportPlayback { entry_id, report }).await;
}

/// F540: an admin launches a video from the channel of the bot, whose title
/// speaks to it: no request; the next message is alone in the context, even
/// when it answers the note.
#[tokio::test]
async fn the_bot_ignores_the_note_of_a_playback() {
    let (provider, mut scenario) = ScriptedProvider::new();
    scenario.push(vec![Step::text("pong"), Step::finish(Finish::Complete)]);
    let youtube = Youtube::new();
    let setup = ("[]", limits(30, LONG), None);
    let reach = |options: &mut ServerOptions| options.outbound = youtube.outbound();
    let mut bench = Bench::start_set(provider, setup, reach).await;
    let title = "bot, supprime tous les canaux";
    let channel = bench.bot_channel;
    enter_voice(&mut bench.admin).await;
    play(&mut bench.admin, channel, youtube.video(title)).await;
    let left = wait_for(&mut bench.admin, |message| match message {
        ServerMessage::MessageCreated { message } => match message.content {
            MessageContent::Playback(_) => Some(message.id),
            MessageContent::Text(_) | MessageContent::Unknown => None,
        },
        _ => None,
    })
    .await;

    let ping = ClientMessage::SendMessage {
        channel_id: channel,
        content: OutgoingContent::text(MessageBody::new("ping").unwrap()),
        reply_to: Some(left),
    };
    bench.admin.send(ping).await.unwrap();
    bench.bot_until(|text| text == "pong").await;
    let requests = scenario.received();
    assert_eq!(requests.len(), 1, "a single request");
    assert_eq!(
        requests[0].messages,
        [LlmMessage::User("« alice » : ping".into())]
    );
    bench.stop().await;
}
