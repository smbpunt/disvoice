//! Screen share of a simulated client (`loadtest --screen`): the sharer
//! announces its share and opens its `screen` session as soon as it joins
//! the channel; the viewer watches the share of its channel a few seconds
//! after the measurement starts (`set_video_views`, then its offer).

use std::time::{Duration, Instant};

use anyhow::bail;
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ClientMessage, MediaSession, RequestId, ServerMessage, ShareAudio, ShareSource, UserId,
    VideoKind, VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
};
use tokio::sync::watch;

use crate::screen::{ScreenLink, ScreenReport, ScreenRole};

/// Role of a client in the shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScreenPart {
    /// Neither sharer nor viewer.
    None,
    /// Shares its screen.
    Sharer,
    /// Watches the share of its channel.
    Viewer,
}

impl ScreenPart {
    /// Name shown in the report.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Sharer => "partageur",
            Self::Viewer => "spectateur",
        }
    }
}

/// Settings of the synthetic shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScreenSettings {
    /// Bitrate of a share, in kbit/s.
    pub(super) kbps: u32,
    /// Frames per second.
    pub(super) fps: u32,
    /// Delay between the start of the measurement and `set_video_views`.
    pub(super) watch_after: Duration,
}

/// Screen share of a client.
pub(super) struct ClientScreen {
    part: ScreenPart,
    settings: ScreenSettings,
    link: Option<ScreenLink>,
    connected: Option<watch::Receiver<bool>>,
    /// Share requests, any refusal of which stops the client.
    requests: Vec<RequestId>,
    watch_at: Option<Instant>,
}

impl ClientScreen {
    /// Share of a client with this role.
    pub(super) fn new(part: ScreenPart, settings: ScreenSettings) -> Self {
        Self {
            part,
            settings,
            link: None,
            connected: None,
            requests: Vec::new(),
            watch_at: None,
        }
    }

    /// Right after joining the channel: a sharer announces its share and
    /// opens its `screen` session.
    pub(super) async fn after_join(
        &mut self,
        connection: &mut Connection,
        me: UserId,
    ) -> anyhow::Result<()> {
        if self.part != ScreenPart::Sharer {
            return Ok(());
        }
        let start = ClientMessage::StartShare {
            source: ShareSource::Screen,
            audio: ShareAudio::WithAudio,
        };
        self.requests.push(connection.send(start).await?);
        let role = ScreenRole::Sharer {
            user: me,
            kbps: self.settings.kbps,
            fps: self.settings.fps,
        };
        self.open(connection, role).await
    }

    /// Ready for the measurement: a sharer waits until its session is established.
    pub(super) fn is_ready(&self) -> bool {
        match self.part {
            ScreenPart::Sharer => self
                .connected
                .as_ref()
                .is_some_and(|connected| *connected.borrow()),
            ScreenPart::None | ScreenPart::Viewer => true,
        }
    }

    /// The measurement starts at `now`: the viewer will watch soon.
    pub(super) fn measure_started(&mut self, now: Instant) {
        if self.part == ScreenPart::Viewer {
            self.watch_at = Some(now + self.settings.watch_after);
        }
    }

    /// Does what is due at `now`: the viewer watches `sharer`.
    pub(super) async fn tick(
        &mut self,
        connection: &mut Connection,
        sharer: Option<UserId>,
        now: Instant,
    ) -> anyhow::Result<()> {
        let (Some(at), Some(sharer)) = (self.watch_at, sharer) else {
            return Ok(());
        };
        if at > now {
            return Ok(());
        }
        self.watch_at = None;
        let watch = ClientMessage::Video(VideoRequest::SetVideoViews {
            views: VideoViews::new(vec![full_view(sharer)])?,
        });
        self.requests.push(connection.send(watch).await?);
        self.open(connection, ScreenRole::Viewer).await
    }

    /// Server message: SDP answer of the `screen` session, or refusal of a
    /// share request.
    pub(super) async fn on_message(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
        if let ServerMessage::SdpAnswer {
            session: MediaSession::Screen,
            sdp,
        } = message
        {
            let Some(link) = &self.link else {
                bail!("« screen » answer without a session");
            };
            link.answer(sdp).await?;
        }
        if let ServerMessage::Error {
            request_id: Some(id),
            error,
        } = message
            && self.requests.contains(id)
        {
            bail!("screen share refused by the server: {error:?}");
        }
        Ok(())
    }

    /// Closes the `screen` session; returns its result.
    pub(super) async fn finish(self) -> anyhow::Result<Option<ScreenReport>> {
        match self.link {
            Some(link) => Ok(Some(link.finish().await?)),
            None => Ok(None),
        }
    }

    async fn open(&mut self, connection: &mut Connection, role: ScreenRole) -> anyhow::Result<()> {
        let local_ip = connection.local_addr()?.ip();
        let (link, offer) = ScreenLink::start(local_ip, role).await?;
        self.connected = Some(link.connected());
        self.link = Some(link);
        self.requests.push(connection.send(offer).await?);
        Ok(())
    }
}

/// Full view of the share of `sharer`, with its sound, on the first slot.
/// A viewer has only one, never replaced: its number does not change.
fn full_view(sharer: UserId) -> VideoView {
    VideoView {
        slot: VideoSlot::FIRST,
        mark: ViewMark::default(),
        user_id: sharer,
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}
