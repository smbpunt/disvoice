//! Videos of a simulated client (`loadtest --screen` or `--webcams`): a
//! sender announces its share and its webcam and opens its `screen` session as
//! soon as it joins the channel; a few seconds after the measurement starts,
//! everyone who watches asks for all the videos of its channel but its own
//! (`set_video_views`, then its offer if it had nothing to send).

use std::time::{Duration, Instant};

use anyhow::bail;
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ClientMessage, LIGHT_FRAME_RATE, LIGHT_SHARE_SIZE, LIGHT_WEBCAM_SIZE, MAX_SHARES_PER_CHANNEL,
    MediaSession, RequestId, ServerMessage, ShareAudio, ShareSource, UserId, VideoEvent, VideoKind,
    VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
    WEBCAM_FRAME_RATE,
};

use super::LoadtestArgs;
use crate::screen::{ScreenLink, ScreenPlan, ScreenReport, Source, Track};

/// Bitrates that the Disvoice client aims at for its light versions.
const LIGHT_SHARE_KBPS: u32 = 800;
const LIGHT_WEBCAM_KBPS: u32 = 300;

/// Versions of all the views, one after the other, with `--change-every`:
/// each version, then a pause, as when a full screen window hides them.
const CHANGES: [ViewVersion; 4] = [
    ViewVersion::Light,
    ViewVersion::Full,
    ViewVersion::Paused,
    ViewVersion::Full,
];

/// No more change this long before the end: its picture must have time to
/// come.
const LAST_CHANGE: Duration = Duration::from_secs(2);

/// Role of a client in the videos; none by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ScreenPart {
    /// Shares its screen.
    pub(super) shares: bool,
    /// Has its webcam on.
    pub(super) films: bool,
    /// Has a slow connection.
    pub(super) slow: bool,
    /// Shares it watches.
    pub(super) seen_shares: usize,
    /// Webcams it watches.
    pub(super) seen_webcams: usize,
}

impl ScreenPart {
    /// Does it watch anything?
    pub(super) fn watches(self) -> bool {
        self.seen_shares + self.seen_webcams > 0
    }

    /// Videos it sends.
    pub(super) fn kinds(self) -> impl Iterator<Item = VideoKind> {
        let share = self.shares.then_some(VideoKind::Share);
        share
            .into_iter()
            .chain(self.films.then_some(VideoKind::Webcam))
    }

    /// Slots of what it watches.
    fn slots(self) -> anyhow::Result<Vec<VideoSlot>> {
        let webcams = MAX_SHARES_PER_CHANNEL..MAX_SHARES_PER_CHANNEL + self.seen_webcams;
        let slots = (0..self.seen_shares).chain(webcams);
        slots.map(|slot| Ok(VideoSlot::new(slot as u64)?)).collect()
    }

    /// Name shown in the report.
    pub(super) fn label(self) -> &'static str {
        match (self.shares, self.films) {
            (true, true) => "partageur, webcam",
            (true, false) => "partageur",
            (false, true) => "webcam",
            (false, false) if self.slow => "spectateur lent",
            (false, false) if self.watches() => "spectateur",
            (false, false) => "",
        }
    }
}

/// Settings of the synthetic videos.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScreenSettings {
    share: Source,
    webcam: Source,
    slow_kbps: u32,
    /// Version of the views at the start.
    version: ViewVersion,
    /// Duration of the measurement.
    lasts: Duration,
    /// Delay between the start of the measurement and `set_video_views`.
    watch_after: Duration,
    change_every: Option<Duration>,
    keyframes_every: Option<Duration>,
}

impl ScreenSettings {
    /// Settings requested by the arguments; definitions and paces are those
    /// that the client offers by default.
    pub(super) fn of(args: &LoadtestArgs) -> Self {
        let video = &args.video;
        let track = |size, fps, kbps| Track { size, fps, kbps };
        Self {
            share: Source {
                kind: VideoKind::Share,
                full: track((1920, 1080), video.share_fps, video.share_kbps),
                light: track(LIGHT_SHARE_SIZE, LIGHT_FRAME_RATE, LIGHT_SHARE_KBPS),
            },
            webcam: Source {
                kind: VideoKind::Webcam,
                full: track((1280, 720), WEBCAM_FRAME_RATE, video.webcam_kbps),
                light: track(LIGHT_WEBCAM_SIZE, LIGHT_FRAME_RATE, LIGHT_WEBCAM_KBPS),
            },
            slow_kbps: video.slow_kbps,
            version: if video.light {
                ViewVersion::Light
            } else {
                ViewVersion::Full
            },
            lasts: Duration::from_secs(args.seconds),
            watch_after: Duration::from_secs(video.watch_after),
            change_every: video.change_every(),
            keyframes_every: video.keyframes_every(),
        }
    }
}

/// Result of the videos of a client.
#[derive(Debug, Clone)]
pub(super) struct ScreenResult {
    /// What its session sent and received.
    pub(super) report: ScreenReport,
    /// The server found its connection slow at least once (F487).
    pub(super) lowered: bool,
}

/// What is due, and when; nothing before the measurement.
#[derive(Debug, Clone, Copy, Default)]
struct Agenda {
    watch: Option<Instant>,
    change: Option<Instant>,
    keyframes: Option<Instant>,
    end: Option<Instant>,
}

/// Videos of a client.
pub(super) struct ClientScreen {
    part: ScreenPart,
    settings: ScreenSettings,
    me: UserId,
    link: Option<ScreenLink>,
    /// Requests about the videos, any refusal of which stops the client.
    requests: Vec<RequestId>,
    views: Vec<VideoView>,
    agenda: Agenda,
    changes: usize,
    lowered: bool,
}

impl ClientScreen {
    /// Videos of the client `me`, with this role.
    pub(super) fn new(part: ScreenPart, settings: ScreenSettings, me: UserId) -> Self {
        Self {
            part,
            settings,
            me,
            link: None,
            requests: Vec::new(),
            views: Vec::new(),
            agenda: Agenda::default(),
            changes: 0,
            lowered: false,
        }
    }

    /// Right after joining the channel: a sender announces its videos and
    /// opens its `screen` session, with the slots of what it will watch.
    pub(super) async fn after_join(&mut self, connection: &mut Connection) -> anyhow::Result<()> {
        for kind in self.part.kinds() {
            let start = match kind {
                VideoKind::Share => ClientMessage::StartShare {
                    source: ShareSource::Screen,
                    audio: ShareAudio::WithAudio,
                },
                VideoKind::Webcam => ClientMessage::Video(VideoRequest::StartWebcam),
            };
            self.requests.push(connection.send(start).await?);
        }
        if self.part.kinds().next().is_some() {
            self.open(connection).await?;
        }
        Ok(())
    }

    /// Ready for the measurement: a sender waits until its session is
    /// established.
    pub(super) fn is_ready(&self) -> bool {
        self.part.kinds().next().is_none()
            || self.link.as_ref().is_some_and(ScreenLink::is_connected)
    }

    /// Videos of its channel, known at warm-up: it will watch all but its own,
    /// the sound of the shares included.
    pub(super) fn know(&mut self, videos: &[(UserId, VideoKind)]) {
        if !self.part.watches() {
            return;
        }
        let (me, version) = (self.me, self.settings.version);
        let others = |wanted| {
            let videos = videos.iter();
            videos.filter(move |(user, kind)| *user != me && *kind == wanted)
        };
        let shares = (0..).zip(others(VideoKind::Share));
        let webcams = (MAX_SHARES_PER_CHANNEL as u64..).zip(others(VideoKind::Webcam));
        let view = |(slot, (user_id, kind)): (u64, &(UserId, VideoKind))| {
            Some(VideoView {
                slot: VideoSlot::new(slot).ok()?,
                // A slot never changes video here: neither does its number.
                mark: ViewMark(1),
                user_id: *user_id,
                kind: *kind,
                version,
                audio: ViewAudio::Off,
            })
        };
        self.views = shares.chain(webcams).filter_map(view).collect();
    }

    /// The measurement starts at `now`: it will watch soon.
    pub(super) fn measure_started(&mut self, now: Instant) {
        if self.part.watches() {
            let watch = now + self.settings.watch_after;
            self.agenda = Agenda {
                watch: Some(watch),
                change: self.settings.change_every.map(|every| watch + every),
                keyframes: self.settings.keyframes_every.map(|every| watch + every),
                end: Some(now + self.settings.lasts),
            };
        }
    }

    /// Does what is due at `now`.
    pub(super) async fn tick(
        &mut self,
        connection: &mut Connection,
        now: Instant,
    ) -> anyhow::Result<()> {
        let due = |at: &mut Instant| *at <= now;
        if self.agenda.watch.take_if(due).is_some() {
            self.watch(connection, self.settings.version).await?;
        }
        if let Some(at) = self.agenda.change.take_if(due) {
            let ends = self.agenda.end.is_none_or(|end| now + LAST_CHANGE >= end);
            if !ends {
                let version = CHANGES[self.changes % CHANGES.len()];
                self.changes += 1;
                self.watch(connection, version).await?;
                self.agenda.change = self.settings.change_every.map(|every| at + every);
            }
        }
        if let Some(at) = self.agenda.keyframes.take_if(due) {
            if let Some(link) = &self.link {
                link.ask_keyframes().await?;
            }
            self.agenda.keyframes = self.settings.keyframes_every.map(|every| at + every);
        }
        Ok(())
    }

    /// Asks for all its views in this version, and opens its session if it is
    /// not yet.
    async fn watch(
        &mut self,
        connection: &mut Connection,
        version: ViewVersion,
    ) -> anyhow::Result<()> {
        for view in &mut self.views {
            view.version = version;
            view.audio = match (view.kind, version) {
                (VideoKind::Share, ViewVersion::Full | ViewVersion::Light) => ViewAudio::On,
                (VideoKind::Webcam, _) | (_, ViewVersion::Paused) => ViewAudio::Off,
            };
        }
        let views = VideoViews::new(self.views.clone())?;
        let request = ClientMessage::Video(VideoRequest::SetVideoViews { views });
        let asked = Instant::now();
        self.requests.push(connection.send(request).await?);
        if self.link.is_none() {
            self.open(connection).await?;
        }
        if let Some(link) = &self.link {
            link.watch(&self.views, asked).await?;
        }
        Ok(())
    }

    /// Server message about the videos: SDP answer of the `screen` session,
    /// versions to send, views lowered, or refusal of a request.
    pub(super) async fn on_message(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
        if let ServerMessage::Video(VideoEvent::VideoViewsServed { views }) = message {
            self.lowered |= !views.as_slice().is_empty();
        }
        if let ServerMessage::Error {
            request_id: Some(id),
            error,
        } = message
            && self.requests.contains(id)
        {
            bail!("video refused by the server: {error:?}");
        }
        let Some(link) = &self.link else {
            return Ok(());
        };
        if let ServerMessage::Video(VideoEvent::VideoVersionsWanted { kind, versions }) = message {
            link.want(*kind, versions.as_slice()).await?;
        }
        if let ServerMessage::SdpAnswer {
            session: MediaSession::Screen,
            sdp,
        } = message
        {
            link.answer(sdp).await?;
        }
        Ok(())
    }

    /// Closes the `screen` session; returns its result.
    pub(super) async fn finish(self) -> anyhow::Result<Option<ScreenResult>> {
        let Some(link) = self.link else {
            return Ok(None);
        };
        Ok(Some(ScreenResult {
            report: link.finish().await?,
            lowered: self.lowered,
        }))
    }

    async fn open(&mut self, connection: &mut Connection) -> anyhow::Result<()> {
        let source = |kind| match kind {
            VideoKind::Share => self.settings.share,
            VideoKind::Webcam => self.settings.webcam,
        };
        let plan = ScreenPlan {
            user: self.me,
            sources: self.part.kinds().map(source).collect(),
            slots: self.part.slots()?,
            slow_kbps: self.part.slow.then_some(self.settings.slow_kbps),
        };
        let local_ip = connection.local_addr()?.ip();
        let (link, offer) = ScreenLink::start(local_ip, plan).await?;
        self.link = Some(link);
        self.requests.push(connection.send(offer).await?);
        Ok(())
    }
}
