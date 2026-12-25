//! Videos as the server tells them (protocol 12).

use disvoice_protocol::{
    ChannelId, ChannelKind, Role, ShareInfo, SharePolicy, UserId, VideoEvent, VideoKind,
    VideoLimits, VideoSlot, ViewMark, ViewVersion, WantedVersions, WebcamInfo,
};

use super::ServerState;

/// Versions of my own videos that someone receives (F468). The server says
/// it once, sometimes before my share is linked to its session, and does not
/// repeat it: the last list is kept here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WantedOfMine {
    /// Of my share.
    pub share: WantedVersions,
    /// Of my webcam.
    pub webcam: WantedVersions,
}

impl WantedOfMine {
    fn of(&mut self, kind: VideoKind) -> &mut WantedVersions {
        match kind {
            VideoKind::Share => &mut self.share,
            VideoKind::Webcam => &mut self.webcam,
        }
    }
}

impl ServerState {
    /// Version really served to this view of mine, under this mark, when my
    /// connection is too slow for what I ask (F487): lighter, or paused if its
    /// picture is cut. `None`: served as asked.
    pub fn lowered_view(&self, slot: VideoSlot, mark: ViewMark) -> Option<ViewVersion> {
        let mut views = self.lowered.as_slice().iter();
        views
            .find(|view| (view.slot, view.mark) == (slot, mark))
            .map(|view| view.version)
    }

    /// Versions of my share or of my webcam to encode and send (F468):
    /// none until the server asks for one.
    pub fn wanted_versions(&self, kind: VideoKind) -> &WantedVersions {
        match kind {
            VideoKind::Share => &self.wanted.share,
            VideoKind::Webcam => &self.wanted.webcam,
        }
    }

    /// Those of both.
    pub fn wanted_of_mine(&self) -> &WantedOfMine {
        &self.wanted
    }

    /// Webcams that are on, in the order they were turned on (F478).
    pub fn webcams(&self) -> &[WebcamInfo] {
        &self.webcams
    }

    /// Limits of the shares and webcams (F470, F472, F473).
    pub fn video_limits(&self) -> VideoLimits {
        self.video_limits
    }

    /// Who watches the share of `sharer`, by increasing identifier (F460):
    /// known to the sharer and the admins only, empty for anyone else.
    pub fn share_watchers(&self, sharer: UserId) -> &[UserId] {
        self.share_watchers.get(&sharer).map_or(&[], Vec::as_slice)
    }

    /// Does the right of this voice channel let me turn on my webcam (F469)?
    /// The server remains the judge.
    pub fn may_film(&self, channel_id: ChannelId) -> bool {
        match self.channel(channel_id).map(|channel| channel.kind) {
            Some(ChannelKind::Voice { webcam, .. }) => self.allows(webcam),
            Some(ChannelKind::Text) | None => false,
        }
    }

    /// Does the right of this voice channel let me share a screen or a window
    /// (F119)? The server remains the judge.
    pub fn may_share(&self, channel_id: ChannelId) -> bool {
        self.channel_share(channel_id)
            .is_some_and(|policy| self.allows(policy))
    }

    fn allows(&self, policy: SharePolicy) -> bool {
        match policy {
            SharePolicy::Everyone => true,
            SharePolicy::Admins => self.role == Role::Admin,
            SharePolicy::Nobody => false,
        }
    }

    pub(super) fn share_started(&mut self, share: ShareInfo) {
        self.share_stopped(share.user_id);
        self.shares.push(share);
    }

    pub(super) fn share_stopped(&mut self, user_id: UserId) {
        self.shares.retain(|share| share.user_id != user_id);
        self.share_watchers.remove(&user_id);
        self.nothing_wanted(user_id, VideoKind::Share);
    }

    fn webcam_stopped(&mut self, user_id: UserId) {
        self.webcams.retain(|webcam| webcam.user_id != user_id);
        self.nothing_wanted(user_id, VideoKind::Webcam);
    }

    /// Someone disconnected: their videos went with them.
    pub(super) fn videos_of_left(&mut self, user_id: UserId) {
        self.share_stopped(user_id);
        self.webcam_stopped(user_id);
    }

    /// The channels I no longer see take their videos with them: the server
    /// does not say that they stop.
    pub(super) fn forget_videos_of_gone_channels(&mut self) {
        let known = |id: ChannelId| self.channels.iter().any(|channel| channel.id == id);
        self.shares.retain(|share| known(share.channel_id));
        self.webcams.retain(|webcam| known(webcam.channel_id));
        let shares = &self.shares;
        self.share_watchers
            .retain(|sharer, _| shares.iter().any(|share| share.user_id == *sharer));
    }

    /// A video that starts or stops is wanted by nobody: the server does not
    /// say it.
    fn nothing_wanted(&mut self, user_id: UserId, kind: VideoKind) {
        if user_id == self.me {
            *self.wanted.of(kind) = WantedVersions::default();
        }
    }

    /// Applies a message of protocol 12.
    pub(super) fn video_event(&mut self, event: &VideoEvent) {
        match event {
            VideoEvent::VideoLimitsChanged { limits } => self.video_limits = *limits,
            // In place: the shares keep the order of their announcement.
            VideoEvent::ShareUpdated { share } => {
                if let Some(known) = self
                    .shares
                    .iter_mut()
                    .find(|known| known.user_id == share.user_id)
                {
                    *known = *share;
                }
            }
            VideoEvent::VideoVersionsWanted { kind, versions } => {
                *self.wanted.of(*kind) = versions.clone();
            }
            VideoEvent::WebcamStarted {
                user_id,
                channel_id,
            } => {
                self.webcam_stopped(*user_id);
                self.webcams.push(WebcamInfo {
                    user_id: *user_id,
                    channel_id: *channel_id,
                });
            }
            VideoEvent::WebcamStopped { user_id, .. } => self.webcam_stopped(*user_id),
            VideoEvent::ShareWatchers { user_id, watchers } => {
                self.share_watchers.insert(*user_id, watchers.clone());
            }
            VideoEvent::VideoViewsServed { views } => self.lowered = views.clone(),
        }
    }
}
