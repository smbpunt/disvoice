//! A simulated client of the load test: connects, joins its voice channel,
//! sends fake frames if it is a speaker and counts what it receives, paced
//! by the phases given by the orchestrator. With `--screen`, it can also
//! share its screen or watch a share (`sharing`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, OutgoingFrame, VoiceSession, connect,
};
use disvoice_protocol::{Bitrate, ChannelId, Nickname, ServerMessage, UserId};
use tokio::sync::{Semaphore, mpsc, watch};

use super::sharing::{ClientScreen, ScreenPart, ScreenSettings};
use super::stats::{Counts, ListenerStats, WARMUP_FLAG};
use crate::screen::ScreenReport;
use crate::synthetic::{self, Header};

/// Test phase, published by the orchestrator.
#[derive(Debug, Clone)]
pub(super) enum Phase {
    /// Connecting and joining the channels.
    Joining,
    /// Speakers send warm-up frames; each waits to hear all those of its
    /// channel (and a sharer, until its `screen` session is established).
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
    /// Sharer of each channel (`--screen`).
    pub(super) sharers: HashMap<ChannelId, UserId>,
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
    /// Settings of the synthetic screen shares.
    pub(super) screen: ScreenSettings,
}

/// Result of a client.
#[derive(Debug)]
pub(super) struct ClientResult {
    pub(super) plan: ClientPlan,
    pub(super) user: UserId,
    pub(super) counts: Counts,
    pub(super) delays_us: Vec<u64>,
    /// Result of its `screen` session, if it opened one.
    pub(super) screen: Option<ScreenReport>,
}

/// Connected client, in its channel.
struct Simulated {
    plan: ClientPlan,
    me: UserId,
    connection: Connection,
    session: VoiceSession,
    screen: ClientScreen,
    /// Sharer of its channel, known at warm-up.
    sharer: Option<UserId>,
    stats: ListenerStats,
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
            user: client.me,
        })
        .await?;
    let mut ticker = tokio::time::interval(Duration::from_millis(20));
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if client.tick().await? {
                    progress.send(Progress::Ready { index: plan.index }).await?;
                }
            }
            message = client.connection.next_message() => {
                let message = message.context("connection interrupted")?;
                client.on_message(&message).await?;
            }
            frame = client.session.next_frame() => {
                let frame = frame.context("voice session closed")?;
                client.stats.record(frame.user_id, &frame.payload, synthetic::now_us());
                if client.warmed_up() {
                    progress.send(Progress::Ready { index: plan.index }).await?;
                }
            }
            changed = phase.changed() => {
                changed.context("orchestrator stopped")?;
                let next = phase.borrow_and_update().clone();
                if client.enter(next) {
                    progress.send(Progress::Ready { index: plan.index }).await?;
                }
                if matches!(client.phase, Phase::Done) {
                    break;
                }
            }
        }
    }
    client.finish().await
}

impl Simulated {
    /// Connects (a limited number at a time), then joins the channel.
    async fn join(plan: ClientPlan, shared: &ClientShared) -> anyhow::Result<Self> {
        let identity = Identity::generate()?;
        let mut request = shared.request.clone();
        request.nickname = Nickname::new(format!("charge-{}-{:02}", shared.tag, plan.index))?;
        let mut known = shared.known.clone();
        let mut connection = {
            let _slot = shared.connect_slots.acquire().await?;
            connect(&request, &identity, &mut known)
                .await
                .with_context(|| format!("connecting client {}", plan.index))?
        };
        let me = connection.welcome().user_id;
        let session = VoiceSession::join(&mut connection, plan.channel).await?;
        let mut screen = ClientScreen::new(plan.screen, shared.screen);
        screen.after_join(&mut connection, me).await?;
        Ok(Self {
            plan,
            me,
            connection,
            session,
            screen,
            sharer: None,
            stats: ListenerStats::new(shared.frames),
            phase: Phase::Joining,
            sent: 0,
            measured: 0,
            frames: shared.frames,
            ready: false,
        })
    }

    /// Every 20 ms: a frame if it speaks, whatever the share is due;
    /// returns `true` if the client has just become ready.
    async fn tick(&mut self) -> anyhow::Result<bool> {
        if self.plan.part == Part::Speaker {
            self.speak();
        }
        self.screen
            .tick(&mut self.connection, self.sharer, Instant::now())
            .await?;
        Ok(self.warmed_up())
    }

    /// New phase; returns `true` if the client declares itself ready right
    /// away (no speaker to wait for).
    fn enter(&mut self, phase: Phase) -> bool {
        if let Phase::WarmUp(roster) = &phase {
            let me = self.me;
            self.sharer = roster.sharers.get(&self.plan.channel).copied();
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
        }
        self.phase = phase;
        self.warmed_up()
    }

    /// True the first time the client hears all its speakers.
    fn warmed_up(&mut self) -> bool {
        if self.ready
            || !matches!(self.phase, Phase::WarmUp(_))
            || !self.stats.is_warm()
            || !self.screen.is_ready()
        {
            return false;
        }
        self.ready = true;
        true
    }

    /// One frame every 20 ms: warm-up first, then measured.
    fn speak(&mut self) {
        let sequence = match self.phase {
            Phase::Joining | Phase::Done => return,
            Phase::WarmUp(_) => WARMUP_FLAG | self.sent,
            Phase::Measure if self.measured < self.frames => {
                self.measured += 1;
                self.measured - 1
            }
            Phase::Measure => return,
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
        // Queue full: frame dropped, counted as such by the listeners.
        let _ = self.session.send_frame(frame);
    }

    async fn on_message(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
        if let Some(reply) = self.session.handle_server_message(message).await? {
            self.connection.send(reply).await?;
        }
        self.screen.on_message(message).await?;
        if let ServerMessage::Disconnected { reason } = message {
            bail!("client {} disconnected: {reason:?}", self.plan.index);
        }
        Ok(())
    }

    async fn finish(self) -> anyhow::Result<ClientResult> {
        let screen = self.screen.finish().await?;
        self.session.close().await;
        // End of test: a failed close changes nothing to the counts.
        let _ = self.connection.close().await;
        let counts = self.stats.counts();
        Ok(ClientResult {
            plan: self.plan,
            user: self.me,
            counts,
            delays_us: self.stats.into_delays(),
            screen,
        })
    }
}
