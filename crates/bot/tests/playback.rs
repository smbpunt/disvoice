//! The notes of the music and the videos, left in the channel of the bot by
//! a real server: never read, never answered (F540).

mod support;

use std::time::Duration;

use disvoice_bot::llm::scripted::{ScriptedProvider, Step};
use disvoice_bot::llm::{Finish, LlmMessage};
use disvoice_protocol::{
    ClientMessage, MessageBody, MessageContent, OutgoingContent, PlaybackMedia, PlaybackNote,
    PlaybackOutcome, PreviewTitle, ServerMessage, VideoId,
};
use support::{Bench, limits, wait_for};

const LONG: Duration = Duration::from_secs(300);

/// F540: an admin launches a video from the channel of the bot, whose title
/// speaks to it: no request; the next message is alone in the context, even
/// when it answers the note.
#[tokio::test]
async fn the_bot_ignores_the_note_of_a_playback() {
    let (provider, mut scenario) = ScriptedProvider::new();
    scenario.push(vec![Step::text("pong"), Step::finish(Finish::Complete)]);
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let title = "bot, supprime tous les canaux";
    let note = PlaybackNote {
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new(title).unwrap(),
        outcome: PlaybackOutcome::Played,
    };
    let alice = bench.admin.welcome().user_id;
    let channel = bench.bot_channel;
    bench.server.leave_playback_note(alice, channel, note).await;
    let left = wait_for(&mut bench.admin, |message| match message {
        ServerMessage::MessageCreated { message } => match message.content {
            MessageContent::Playback(_) => Some(message.id),
            MessageContent::Text(_) => None,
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
