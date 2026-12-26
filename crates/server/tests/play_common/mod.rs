//! Tools for the tests of what the voice channels play: a real server whose
//! playback time is moved by hand, an admin who reads everything from outside
//! the channels, and members seated in voice without audio.
//!
//! Nothing here waits for real time: before the time moves, and before
//! anything is read, the playback task is known to be up to date.

#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ClientMessage, CurrentPlayback, ErrorCode, MessageBody, OutgoingContent,
    PlaybackAction, PlaybackDuration, PlaybackEntry, PlaybackEntryId, PlaybackEvent,
    PlaybackPosition, PlaybackReport, PlaybackRequest, PlaybackState, PreviewTitle, SelfVoice,
    ServerMessage, VideoId,
};
use disvoice_server::{ManualTimer, RunningServer, ServerOptions, start};
use tempfile::TempDir;

use crate::common::{Client, config_with_admin, options};
use crate::files_common::Session;

/// Channels of the tests: the last one, where nothing ever plays, tells the
/// admin that what they asked before was answered.
pub const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"jeu\"\ntype = \"voice\"\n\
     [[channels]]\nname = \"coulisses\"\ntype = \"voice\"\naudience = \"admins\"\n\
     [[channels]]\nname = \"repère\"\ntype = \"voice\"\n";

/// A server and its admin "root", who is in no voice channel.
pub struct Bench {
    pub server: RunningServer,
    pub data: TempDir,
    pub timer: Arc<ManualTimer>,
    pub root: Session,
    marks: u32,
}

/// What a channel plays, as an admin sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub current: Option<CurrentPlayback>,
    pub volume: u64,
    pub waiting: Vec<PlaybackEntry>,
}

impl Shown {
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
        let admin = Client::new();
        let timer = Arc::new(ManualTimer::default());
        let options = ServerOptions {
            playback_timer: timer.clone(),
            ..options(config_with_admin(&admin, channels), data.path())
        };
        let server = start(options).await.expect("server start");
        let root = Session::open(server.local_addr(), &admin, "root").await;
        Self {
            server,
            data,
            timer,
            root,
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

    /// Launches a video from the channel where `session` is, as a link
    /// written in "général" will do; its place.
    pub async fn launch(&self, session: &Session, title: &str) -> Result<u64, ErrorCode> {
        let video_id = VideoId::new("dQw4w9WgXcQ").unwrap();
        let title = PreviewTitle::new(title).unwrap();
        let text = self.channel("général");
        let launched = self
            .server
            .launch_playback(session.user_id, text, (video_id, title));
        launched.await.map(|place| place.get())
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
        watch(session, entry).await.unwrap();
        plays(session, entry, seconds, 0).await.unwrap();
        entry
    }

    /// What this channel plays now, read by the admin.
    pub async fn state(&mut self, channel: ChannelId) -> Shown {
        let mark = self.channel("repère");
        for channel_id in [channel, mark] {
            let request = PlaybackRequest::FetchPlayback { channel_id };
            let request = ClientMessage::Playback(request);
            self.marks += 1;
            // Its answer comes before or after what it asks for.
            self.root.raw.send(1_000_000 + self.marks, request).await;
        }
        let mut shown = Shown {
            current: None,
            volume: 0,
            waiting: Vec::new(),
        };
        loop {
            match self.root.next().await {
                ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
                    channel_id,
                    current,
                }) if channel_id == channel => shown.current = current,
                ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
                    channel_id,
                    volume,
                    entries,
                }) => {
                    if channel_id == mark {
                        return shown;
                    }
                    if channel_id == channel {
                        shown.volume = volume.get();
                        shown.waiting = entries.into_inner();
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
    let report = PlaybackReport::Playing {
        duration_ms: PlaybackDuration::new(length * 1000).unwrap(),
        position_ms: at(position),
    };
    ask(
        session,
        PlaybackRequest::ReportPlayback { entry_id, report },
    )
    .await
}

/// This position, in seconds.
pub fn at(seconds: u64) -> PlaybackPosition {
    PlaybackPosition::new(seconds * 1000).unwrap()
}
