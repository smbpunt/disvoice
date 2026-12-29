//! A simulated client of the load test: connects, joins its voice channel,
//! sends fake frames if it is a speaker and counts what it receives, paced
//! by the phases given by the orchestrator. It can also send and watch
//! videos (`sharing`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, IncomingFrame, KnownServers, OutgoingFrame, VoiceSession,
    connect,
};
use disvoice_protocol::{Bitrate, ChannelId, Nickname, ServerMessage, UserId, VideoKind};
use tokio::sync::{Semaphore, mpsc, watch};

use super::music::{self, HeardMusic, MusicPart, is_music, with_music};
use super::sharing::{ClientScreen, ScreenPart, ScreenResult, ScreenSettings};
use super::stats::{Counts, ListenerStats, WARMUP_FLAG};
use crate::synthetic::{self, Header};

/// Test phase, published by the orchestrator.
#[derive(Debug, Clone)]
pub(super) enum Phase {
    /// Connecting and joining the channels.
    Joining,
    /// Speakers send warm-up frames; each waits to hear all those of its
    /// channel (and a sender, until its `screen` session is established).
    WarmUp(Arc<Roster>),
    /// Measurement: each speaker sends exactly the planned number of frames.
    Measure,
    /// End: everyone returns their counts.
    Done,
}

/// Speakers of each channel.
pub(super) type Speakers = HashMap<ChannelId, Vec<UserId>>;

/// Who does what, known once everyone has joined.
#[derive(Debug, Default)]
pub(super) struct Roster {
    /// Speakers of each channel.
    pub(super) speakers: Speakers,
    /// Videos of each channel.
    pub(super) videos: HashMap<ChannelId, Vec<(UserId, VideoKind)>>,
}

/// Role of a client in its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// Sends frames and listens.
    Speaker,
    /// Listens only.
    Listener,
}

impl Part {
    /// Name shown in the report.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Speaker => "locuteur",
            Self::Listener => "auditeur",
        }
    }
}

/// Progress of a client, for the orchestrator.
#[derive(Debug)]
pub(super) enum Progress {
    /// Joined its voice channel.
    Joined { index: usize, user: UserId },
    /// Hears all the speakers of its channel.
    Ready { index: usize },
}

/// Role of a client.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClientPlan {
    pub(super) index: usize,
    pub(super) channel: ChannelId,
    pub(super) bitrate: Bitrate,
    pub(super) part: Part,
    pub(super) screen: ScreenPart,
    pub(super) music: MusicPart,
}

/// What all simulated clients share.
pub(super) struct ClientShared {
    pub(super) request: ConnectRequest,
    /// Nickname suffix, specific to this run (unique nicknames, F04).
    pub(super) tag: String,
    pub(super) known: KnownServers,
    /// Simultaneous authentications: the server refuses more than 5 per IP.
    pub(super) connect_slots: Semaphore,
    /// Measured frames per speaker.
    pub(super) frames: u64,
    /// Settings of the synthetic videos.
    pub(super) screen: ScreenSettings,
    /// Text channel the music is launched from; `None`: no music.
    pub(super) music_from: Option<ChannelId>,
}

/// Result of a client.
#[derive(Debug)]
pub(super) struct ClientResult {
    pub(super) plan: ClientPlan,
    pub(super) user: UserId,
    pub(super) counts: Counts,
    pub(super) delays_us: Vec<u64>,
    /// Result of its `screen` session, if it opened one.
    pub(super) screen: Option<ScreenResult>,
    /// Music it heard during the measurement.
    pub(super) music: HeardMusic,
}

/// Connected client, in its channel.
struct Simulated {
    connection: Connection,
    session: VoiceSession,
    state: ClientState,
}

/// Where a client stands in the test, without its connections.
struct ClientState {
    plan: ClientPlan,
    me: UserId,
    screen: ClientScreen,
    stats: ListenerStats,
    /// Music it hears; `None`: there is none.
    music: Option<HeardMusic>,
    phase: Phase,
    /// Frames sent (RTP numbering).
    sent: u64,
    /// Measured frames sent.
    measured: u64,
    frames: u64,
    ready: bool,
}

/// Runs a client until the `Done` phase.
pub(super) async fn run(
    plan: ClientPlan,
    shared: Arc<ClientShared>,
    mut phase: watch::Receiver<Phase>,
    progress: mpsc::Sender<Progress>,
) -> anyhow::Result<ClientResult> {
    let mut client = Simulated::join(plan, &shared).await?;
    progress
        .send(Progress::Joined {
            index: plan.index,
            user: client.state.me,
        })
        .await?;
    let mut ticker = tokio::time::interval(Duration::from_millis(20));
    loop {
        let ready = tokio::select! {
            _ = ticker.tick() => client.tick().await?,
            message = client.connection.next_message() => {
                let message = message.context("connection interrupted")?;
                client.on_message(&message).await?;
                false
            }
            frame = client.session.next_frame() => {
                let frame = frame.context("voice session closed")?;
                client.state.receive(&frame, &mut phase)?
            }
            changed = phase.changed() => {
                changed.context("orchestrator stopped")?;
                client.state.follow(&mut phase)
            }
        };
        if ready {
            progress.send(Progress::Ready { index: plan.index }).await?;
        }
        if matches!(client.state.phase, Phase::Done) {
            break;
        }
    }
    client.finish().await
}

impl Simulated {
    /// Connects (a limited number at a time), then joins the channel.
    async fn join(plan: ClientPlan, shared: &ClientShared) -> anyhow::Result<Self> {
        let mut connection = connect_as(shared, &format!("{:02}", plan.index)).await?;
        let me = connection.welcome().user_id;
        let session = VoiceSession::join(&mut connection, plan.channel).await?;
        let mut screen = ClientScreen::new(plan.screen, shared.screen, me);
        screen.after_join(&mut connection).await?;
        music::after_join(&plan, shared, &mut connection).await?;
        let mut state = ClientState::new(plan, me, screen, shared.frames);
        state.music = shared.music_from.map(|_| HeardMusic::default());
        Ok(Self {
            connection,
            session,
            state,
        })
    }

    /// Every 20 ms: a frame if it speaks, whatever its videos are due;
    /// returns `true` if the client has just become ready.
    async fn tick(&mut self) -> anyhow::Result<bool> {
        if let Some(frame) = self.state.speak() {
            // Queue full: frame dropped, counted as such by the listeners.
            let _ = self.session.send_frame(frame);
        }
        self.state
            .screen
            .tick(&mut self.connection, Instant::now())
            .await?;
        Ok(self.state.warmed_up())
    }

    async fn on_message(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
        let told = with_music(message)?;
        if let Some(reply) = self.session.handle_server_message(&told).await? {
            self.connection.send(reply).await?;
        }
        self.state.screen.on_message(message).await?;
        if let ServerMessage::Disconnected { reason } = message {
            bail!("client {} disconnected: {reason:?}", self.state.plan.index);
        }
        Ok(())
    }

    async fn finish(self) -> anyhow::Result<ClientResult> {
        let screen = self.state.screen.finish().await?;
        self.session.close().await;
        // End of test: a failed close changes nothing to the counts.
        let _ = self.connection.close().await;
        let counts = self.state.stats.counts();
        Ok(ClientResult {
            plan: self.state.plan,
            user: self.state.me,
            counts,
            delays_us: self.state.stats.into_delays(),
            screen,
            music: self.state.music.unwrap_or_default(),
        })
    }
}

/// Connects a new identity under this name (a limited number at a time).
pub(super) async fn connect_as(shared: &ClientShared, name: &str) -> anyhow::Result<Connection> {
    let identity = Identity::generate()?;
    let mut request = shared.request.clone();
    request.nickname = Nickname::new(format!("charge-{}-{name}", shared.tag))?;
    let mut known = shared.known.clone();
    let _slot = shared.connect_slots.acquire().await?;
    connect(&request, &identity, &mut known)
        .await
        .with_context(|| format!("connecting client {name}"))
}

impl ClientState {
    fn new(plan: ClientPlan, me: UserId, screen: ClientScreen, frames: u64) -> Self {
        Self {
            plan,
            me,
            screen,
            stats: ListenerStats::new(frames),
            music: None,
            phase: Phase::Joining,
            sent: 0,
            measured: 0,
            frames,
            ready: false,
        }
    }

    /// Records a frame of a speaker, or of the music; returns `true` if the
    /// client has just become ready.
    fn receive(
        &mut self,
        frame: &IncomingFrame,
        phase: &mut watch::Receiver<Phase>,
    ) -> anyhow::Result<bool> {
        match &mut self.music {
            Some(music) if is_music(frame.user_id) => {
                music.record(&frame.payload, frame.rtp_time, synthetic::now_us());
                Ok(self.warmed_up())
            }
            Some(_) | None => self.hear(frame.user_id, &frame.payload, phase),
        }
    }

    /// Records a frame received on the track of `speaker`; returns `true` if
    /// the client has just become ready.
    ///
    /// A speaker told of the warm-up first can be heard before this client
    /// has looked at the phase: a phase already published is entered first,
    /// or the frame would come from a speaker not expected yet. The frame
    /// counts whatever the phase, `Done` included.
    fn hear(
        &mut self,
        speaker: UserId,
        payload: &[u8],
        phase: &mut watch::Receiver<Phase>,
    ) -> anyhow::Result<bool> {
        let published = phase.has_changed().context("orchestrator stopped")?;
        let ready = published && self.follow(phase);
        self.stats.record(speaker, payload, synthetic::now_us());
        Ok(ready || self.warmed_up())
    }

    /// Enters the published phase; returns `true` if the client has just
    /// become ready.
    fn follow(&mut self, phase: &mut watch::Receiver<Phase>) -> bool {
        let next = phase.borrow_and_update().clone();
        self.enter(next)
    }

    /// New phase; returns `true` if the client declares itself ready right
    /// away (no speaker to wait for).
    fn enter(&mut self, phase: Phase) -> bool {
        if let Phase::WarmUp(roster) = &phase {
            let me = self.me;
            let videos = roster.videos.get(&self.plan.channel);
            self.screen
                .know(videos.map(Vec::as_slice).unwrap_or_default());
            let others = roster
                .speakers
                .get(&self.plan.channel)
                .into_iter()
                .flatten()
                .copied()
                .filter(|speaker| *speaker != me);
            self.stats.expect(others);
        }
        if matches!(phase, Phase::Measure) {
            self.screen.measure_started(Instant::now());
            if let Some(music) = &mut self.music {
                music.restart();
            }
        }
        self.phase = phase;
        self.warmed_up()
    }

    /// True the first time the client hears all its speakers, and the music.
    fn warmed_up(&mut self) -> bool {
        if self.ready
            || !matches!(self.phase, Phase::WarmUp(_))
            || !self.stats.is_warm()
            || !self.screen.is_ready()
            || self.music.as_ref().is_some_and(|music| !music.is_heard())
        {
            return false;
        }
        self.ready = true;
        true
    }

    /// One frame every 20 ms if it speaks: warm-up first, then measured.
    fn speak(&mut self) -> Option<OutgoingFrame> {
        if self.plan.part != Part::Speaker {
            return None;
        }
        let sequence = match self.phase {
            Phase::Joining | Phase::Done => return None,
            Phase::WarmUp(_) => WARMUP_FLAG | self.sent,
            Phase::Measure if self.measured < self.frames => {
                self.measured += 1;
                self.measured - 1
            }
            Phase::Measure => return None,
        };
        let header = Header {
            sender: self.me.get(),
            sequence,
            sent_at_us: synthetic::now_us(),
        };
        let payload = synthetic::encode(header, synthetic::frame_bytes(self.plan.bitrate));
        let frame = OutgoingFrame {
            sequence: self.sent,
            payload,
        };
        self.sent += 1;
        Some(frame)
    }
}

#[cfg(test)]
mod tests;
