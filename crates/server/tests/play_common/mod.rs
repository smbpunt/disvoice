//! Tools for the tests of what the voice channels play: a real server whose
//! playback time is moved by hand, whose YouTube is a fake one, an admin who
//! reads everything from outside the channels, and members seated in voice
//! without audio.
//!
//! Nothing here waits for real time: before the time moves, and before
//! anything is read, the playback task is known to be up to date.

#![allow(dead_code)]

mod launches;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::common::start;
use disvoice_protocol::{
    ChannelId, ClientMessage, CurrentPlayback, ErrorCode, MessageBody, MessageId, OutgoingContent,
    PlaybackAction, PlaybackDuration, PlaybackEntry, PlaybackEntryId, PlaybackEvent, PlaybackMedia,
    PlaybackPosition, PlaybackQueue, PlaybackQueueChange, PlaybackReport, PlaybackRequest,
    PlaybackState, PlaybackTarget, SelfVoice, ServerMessage, Timestamp,
};
use disvoice_server::{ManualClock, ManualTimer, RunningServer, ServerOptions};
use tempfile::TempDir;

use crate::common::{Client, config_with_admin, options};
use crate::files_common::Session;
use crate::youtube_common::Youtube;

pub use launches::*;

/// Channels of the tests: the last one, where nothing ever plays, tells the
/// admin that what they asked before was answered.
pub const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"jeu\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"coulisses\"\ntype = \"voice\"\nview = []\n\
     [[channels]]\nname = \"repère\"\ntype = \"voice\"\n";

/// A server and its admin "root", who is in no voice channel.
pub struct Bench {
    pub server: RunningServer,
    pub data: TempDir,
    pub timer: Arc<ManualTimer>,
    pub clock: Arc<ManualClock>,
    pub youtube: Youtube,
    pub root: Session,
    admin: Client,
    /// Channels of its file, kept for a restart.
    channels: String,
    marks: u32,
}

/// The music or the videos of a channel, as an admin sees them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub current: Option<CurrentPlayback>,
    pub waiting: Vec<PlaybackEntry>,
}

impl Shown {
    /// Its queue once this change is applied.
    fn change(&mut self, change: PlaybackQueueChange) {
        let queue = PlaybackQueue::new(std::mem::take(&mut self.waiting)).unwrap();
        self.waiting = queue.changed(change).into_inner();
    }

    /// State and position in seconds of the current entry.
    pub fn at(&self) -> (PlaybackState, u64) {
        let clock = self.current.as_ref().expect("an entry").clock;
        (clock.state, clock.position_ms.get() / 1000)
    }

    /// The current entry.
    pub fn id(&self) -> PlaybackEntryId {
        self.current.as_ref().expect("an entry").entry.entry_id
    }

    /// Every title, the current one first.
    pub fn titles(&self) -> Vec<&str> {
        let current = self.current.iter().map(|current| &current.entry);
        let all = current.chain(&self.waiting);
        all.map(|entry| entry.title.as_str()).collect()
    }
}

impl Bench {
    pub async fn start() -> Self {
        Self::with_channels(CHANNELS).await
    }

    /// Same, with these channels in the file.
    pub async fn with_channels(channels: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        Self::on(data, Client::new(), channels.to_owned()).await
    }

    /// The server stops, then starts again on the same data; everyone else has
    /// to connect again. Its clock and its YouTube are new ones.
    pub async fn restart(self) -> Self {
        let Self {
            server,
            data,
            admin,
            channels,
            ..
        } = self;
        server.shutdown().await;
        Self::on(data, admin, channels).await
    }

    async fn on(data: TempDir, admin: Client, channels: String) -> Self {
        let timer = Arc::new(ManualTimer::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000_000)));
        let youtube = Youtube::new();
        let options = ServerOptions {
            playback_timer: timer.clone(),
            clock: clock.clone(),
            outbound: youtube.outbound(),
            ..options(config_with_admin(&admin, &channels), data.path())
        };
        let server = start(options).await.expect("server start");
        let root = Session::open(server.local_addr(), &admin, "root").await;
        Self {
            server,
            data,
            timer,
            clock,
            youtube,
            root,
            admin,
            channels,
            marks: 0,
        }
    }

    pub fn channel(&self, name: &str) -> ChannelId {
        self.root.channel(name)
    }

    /// A newcomer, out of voice.
    pub async fn member(&self, nickname: &str) -> Session {
        Session::open(self.server.local_addr(), &Client::new(), nickname).await
    }

    /// A newcomer in this voice channel.
    pub async fn seated(&self, nickname: &str, channel: ChannelId) -> Session {
        let mut member = self.member(nickname).await;
        join(&mut member, channel).await.unwrap();
        member
    }

    /// Launches a video of this title from the channel where `session` is, by
    /// its link written in "général"; its place. Long enough after the one
    /// before for the rate of a member never to stop it.
    pub async fn launch(&self, session: &mut Session, title: &str) -> Launched {
        self.launch_told(session, title).await.0
    }

    /// Same, with what `session` was told meanwhile.
    pub async fn launch_told(
        &self,
        session: &mut Session,
        title: &str,
    ) -> (Launched, Vec<ServerMessage>) {
        self.clock.advance_seconds(7);
        let video_id = self.youtube.video(title);
        let target = PlaybackTarget::Video { video_id };
        let request = video(self.channel("général"), target);
        launch(session, request).await
    }

    /// Launches this video, watches it and says that it plays, from its
    /// start; its identifier.
    pub async fn play(
        &mut self,
        session: &mut Session,
        channel: ChannelId,
        (title, seconds): (&str, u64),
    ) -> PlaybackEntryId {
        assert_eq!(self.launch(session, title).await, Ok(0));
        let entry = self.state(channel).await.id();
        self.noted(channel).await;
        watch(session, entry).await.unwrap();
        plays(session, entry, seconds, 0).await.unwrap();
        entry
    }

    /// The message of the video that plays in this channel, once its note is
    /// written and told: until then, `playback_changed` can come at any time.
    pub async fn noted(&mut self, channel: ChannelId) -> MessageId {
        let written = async {
            loop {
                let [_, videos] = self.both(channel).await;
                if let Some(note) = videos.current.expect("a video").note {
                    return note;
                }
            }
        };
        let limit = Duration::from_secs(15);
        tokio::time::timeout(limit, written).await.expect("a note")
    }

    /// The videos of this channel now, read by the admin; it has no music.
    pub async fn state(&mut self, channel: ChannelId) -> Shown {
        let [music, videos] = self.both(channel).await;
        assert_eq!(music, Shown::default(), "read both");
        videos
    }

    /// The music of this channel now, read by the admin; it has no video.
    pub async fn music(&mut self, channel: ChannelId) -> Shown {
        let [music, videos] = self.both(channel).await;
        assert_eq!(videos, Shown::default(), "read both");
        music
    }

    /// The music, then the videos of this channel now, read by the admin.
    pub async fn both(&mut self, channel: ChannelId) -> [Shown; 2] {
        let mark = self.channel("repère");
        for channel_id in [channel, mark] {
            let request = PlaybackRequest::FetchPlayback { channel_id };
            let request = ClientMessage::Playback(request);
            self.marks += 1;
            // Its answer comes before or after what it asks for.
            self.root.raw.send(1_000_000 + self.marks, request).await;
        }
        let mut both: BTreeMap<PlaybackMedia, Shown> = BTreeMap::new();
        loop {
            match self.root.next().await {
                ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
                    channel_id,
                    media,
                    current,
                }) if channel_id == channel => both.entry(media).or_default().current = current,
                ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
                    channel_id,
                    media,
                    change,
                }) => {
                    if (channel_id, media) == (mark, PlaybackMedia::Video) {
                        return PlaybackMedia::ALL
                            .map(|media| both.remove(&media).unwrap_or_default());
                    }
                    if channel_id == channel {
                        both.entry(media).or_default().change(change);
                    }
                }
                _ => {}
            }
        }
    }

    /// The playback task took everything that was acknowledged.
    pub async fn settle(&mut self) {
        let mark = self.channel("jeu");
        self.state(mark).await;
    }

    /// Moves the time, once what was acknowledged is taken into account.
    pub async fn advance(&mut self, seconds: u64) {
        self.settle().await;
        self.timer.advance(Duration::from_secs(seconds));
    }

    /// Everything `session` was told up to now: a message of the admin in
    /// "général" comes after it.
    pub async fn told(&mut self, session: &mut Session) -> Vec<ServerMessage> {
        self.settle().await;
        self.marks += 1;
        let mark = format!("repère {}", self.marks);
        let request = ClientMessage::SendMessage {
            channel_id: self.channel("général"),
            content: OutgoingContent::text(MessageBody::new(&mark).unwrap()),
            reply_to: None,
        };
        self.root.ask(request).await.0.unwrap();
        let mut told = Vec::new();
        loop {
            let message = session.next().await;
            if written(&message) == Some(mark.as_str()) {
                return told;
            }
            told.push(message);
        }
    }
}

/// Text of this message, if it is the creation of one.
fn written(message: &ServerMessage) -> Option<&str> {
    match message {
        ServerMessage::MessageCreated { message } => {
            message.content.as_text()?.body().map(MessageBody::as_str)
        }
        _ => None,
    }
}

/// Only what is said of music and videos.
pub fn playback_events(messages: &[ServerMessage]) -> Vec<&PlaybackEvent> {
    let events = messages.iter().filter_map(|message| match message {
        ServerMessage::Playback(event) => Some(event),
        _ => None,
    });
    events.collect()
}

/// `join_voice`, then what the channel plays.
pub async fn join(session: &mut Session, channel_id: ChannelId) -> Result<(), ErrorCode> {
    let request = ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    };
    session.ask(request).await.0
}

pub async fn leave(session: &mut Session) {
    session.ask(ClientMessage::LeaveVoice).await.0.unwrap();
}

/// A request of music or video.
pub async fn ask(session: &mut Session, request: PlaybackRequest) -> Result<(), ErrorCode> {
    session.ask(ClientMessage::Playback(request)).await.0
}

pub async fn control(
    session: &mut Session,
    entry_id: PlaybackEntryId,
    action: PlaybackAction,
) -> Result<(), ErrorCode> {
    ask(
        session,
        PlaybackRequest::ControlPlayback { entry_id, action },
    )
    .await
}

pub async fn watch(session: &mut Session, entry_id: PlaybackEntryId) -> Result<(), ErrorCode> {
    ask(session, PlaybackRequest::WatchPlayback { entry_id }).await
}

pub async fn unwatch(session: &mut Session, entry_id: PlaybackEntryId) -> Result<(), ErrorCode> {
    ask(session, PlaybackRequest::UnwatchPlayback { entry_id }).await
}

/// `report_playback`: a video of `length` seconds plays, at `position`.
pub async fn plays(
    session: &mut Session,
    entry_id: PlaybackEntryId,
    length: u64,
    position: u64,
) -> Result<(), ErrorCode> {
    let played = PlaybackReport::Playing {
        duration_ms: PlaybackDuration::new(length * 1000).unwrap(),
        position_ms: at(position),
    };
    report(session, entry_id, played).await
}

/// `report_playback`.
pub async fn report(
    session: &mut Session,
    entry_id: PlaybackEntryId,
    report: PlaybackReport,
) -> Result<(), ErrorCode> {
    let request = PlaybackRequest::ReportPlayback { entry_id, report };
    ask(session, request).await
}

/// This position, in seconds.
pub fn at(seconds: u64) -> PlaybackPosition {
    PlaybackPosition::new(seconds * 1000).unwrap()
}
