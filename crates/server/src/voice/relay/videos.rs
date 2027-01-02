//! Announced videos and who watches them (F118, F120, F124, F456, F460, F461,
//! F468, F470, F476, F487): signaling and state. The rules live in `voice::shares`,
//! `voice::webcams`, `voice::views`, `voice::versions` and `voice::watchers`;
//! here, their effects on presence and broadcasts. The screen task, which
//! relays the media, learns each change (`VoiceEvent`).

use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, ServedViews, ServerMessage, ShareAudio, ShareEnd, ShareSource,
    ShareStopReason, UserId, VideoEvent, VideoKind, VideoLimits, VideoView, VideoViews,
};

use super::{Notice, Relay};
use crate::rights::Ownership;
use crate::voice::VoiceSnapshot;
use crate::voice::presence::{Participant, Seat};
use crate::voice::screen::VoiceEvent;
use crate::voice::views::{LoweredView, VideoId, ViewsLowered};

/// A whole screen has no window that closes (F555): whatever the client says,
/// its sharer stopped it.
fn plausible_reason(source: ShareSource, reason: ShareStopReason) -> ShareStopReason {
    match (source, reason) {
        (ShareSource::Screen, ShareStopReason::SourceClosed) => ShareStopReason::Stopped,
        (ShareSource::Screen | ShareSource::Window | ShareSource::Unknown, reason) => reason,
    }
}

/// Reason for the stop of a video requested by its sender or by an admin
/// (F124, F477). The client of the sharer alone knows that its window closed
/// (F555): nobody else is believed, and the stop itself is never refused for it.
fn stop_reason(ownership: Ownership, claimed: ShareEnd) -> ShareStopReason {
    match (ownership, claimed) {
        (Ownership::Own, ShareEnd::Requested) => ShareStopReason::Stopped,
        (Ownership::Own, ShareEnd::SourceClosed) => ShareStopReason::SourceClosed,
        (Ownership::Others, ShareEnd::Requested | ShareEnd::SourceClosed) => {
            ShareStopReason::StoppedByAdmin
        }
    }
}

impl Relay {
    /// Seat of the session of `who`, if they are in voice.
    pub(crate) fn seat_of(&self, Participant { user, serial }: Participant) -> Option<Seat> {
        let seat = self.presence.seat_of(user);
        seat.filter(|seat| seat.serial == serial)
    }

    /// Voice channel of the session of `who`, if they are in one.
    fn seat_channel(&self, who: Participant) -> Option<ChannelId> {
        self.seat_of(who).map(|seat| seat.channel)
    }

    /// Was `user` moved where they are without seeing it (F110)?
    pub(super) fn is_guest(&self, user: UserId) -> bool {
        let seat = self.presence.seat_of(user);
        seat.is_some_and(|seat| seat.guest)
    }

    /// May the sender of this video send it in this channel, where they are
    /// (F119, F469)?
    pub(super) fn may_send_video(
        &self,
        video: VideoId,
        channel: ChannelId,
    ) -> Result<(), ErrorCode> {
        let occupant = (video.user, self.is_guest(video.user));
        self.rights.may_send_video(occupant, channel, video.kind)
    }

    /// Announces the share of `who` in the channel where they are:
    /// `invalid_state` outside voice, `forbidden` without the right (F119).
    pub(crate) fn start_share(
        &mut self,
        who: Participant,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ErrorCode> {
        let channel = self.may_start(who, VideoKind::Share)?;
        let share = self.shares.start(who.user, channel, source, audio)?;
        self.tell_screen(VoiceEvent::ShareStarted(who.user, audio));
        let started = ServerMessage::ShareStarted { share };
        self.notices.push(Notice::Channel(channel, started));
        Ok(())
    }

    /// Announces the webcam of `who` (F470), like a share.
    pub(crate) fn start_webcam(&mut self, who: Participant) -> Result<(), ErrorCode> {
        let channel = self.may_start(who, VideoKind::Webcam)?;
        self.webcams.start(who.user, channel)?;
        self.tell_screen(VoiceEvent::WebcamStarted(who.user));
        let started = ServerMessage::Video(VideoEvent::WebcamStarted {
            user_id: who.user,
            channel_id: channel,
        });
        self.notices.push(Notice::Channel(channel, started));
        Ok(())
    }

    /// The channel where `who` is, if they may send a video of this kind
    /// there.
    fn may_start(&self, who: Participant, kind: VideoKind) -> Result<ChannelId, ErrorCode> {
        let channel = self.seat_channel(who).ok_or(ErrorCode::InvalidState)?;
        let user = who.user;
        self.may_send_video(VideoId { user, kind }, channel)?;
        Ok(channel)
    }

    /// The share of `who` changes source or sound (F456): neither its viewers
    /// nor its place change. `invalid_state` outside voice, `not_found`
    /// without a share; the same share again announces nothing.
    pub(crate) fn update_share(
        &mut self,
        who: Participant,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ErrorCode> {
        self.seat_channel(who).ok_or(ErrorCode::InvalidState)?;
        let before = self.shares.of(who.user).ok_or(ErrorCode::NotFound)?;
        let share = self
            .shares
            .update(who.user, source, audio)
            .ok_or(ErrorCode::NotFound)?;
        if share == before {
            return Ok(());
        }
        self.tell_screen(VoiceEvent::ShareUpdated(who.user, audio));
        let updated = ServerMessage::Video(VideoEvent::ShareUpdated { share });
        self.notices
            .push(Notice::Channel(share.channel_id, updated));
        Ok(())
    }

    /// `by` stops this video, theirs or, for whoever moderates the voice, that of
    /// another in a channel they see (F124, F477, F600); `claimed`: why, according to them. `not_found` if it is not on.
    pub(crate) fn stop_video_by(
        &mut self,
        by: UserId,
        video: VideoId,
        claimed: ShareEnd,
    ) -> Result<(), ErrorCode> {
        let (stopper, sender) = (self.seated(by), self.seated(video.user));
        self.rights.may_stop_video(stopper, sender)?;
        let reason = stop_reason(Ownership::of(by, video.user), claimed);
        self.stop_video(video, reason)
    }

    /// Stops this video and tells those who see its channel; `not_found` if
    /// it is not on.
    pub(crate) fn stop_video(
        &mut self,
        video: VideoId,
        reason: ShareStopReason,
    ) -> Result<(), ErrorCode> {
        let user_id = video.user;
        let (channel_id, stopped) = match video.kind {
            VideoKind::Share => {
                let share = self.shares.stop(user_id).ok_or(ErrorCode::NotFound)?;
                let channel_id = share.channel_id;
                let reason = plausible_reason(share.source, reason);
                self.told_watchers.stopped(user_id);
                let stopped = ServerMessage::ShareStopped {
                    user_id,
                    channel_id,
                    reason,
                };
                (channel_id, stopped)
            }
            VideoKind::Webcam => {
                let webcam = self.webcams.stop(user_id).ok_or(ErrorCode::NotFound)?;
                let channel_id = webcam.channel_id;
                let stopped = ServerMessage::Video(VideoEvent::WebcamStopped {
                    user_id,
                    channel_id,
                    reason,
                });
                (channel_id, stopped)
            }
        };
        self.views.stopped(video);
        self.told.stopped(video);
        self.tell_screen(VoiceEvent::VideoStopped(video));
        self.notices.push(Notice::Channel(channel_id, stopped));
        Ok(())
    }

    /// Stops all that `user` sends, share and webcam (F124, F476): every
    /// departure from a voice channel goes through here.
    pub(super) fn stop_videos_of(&mut self, user: UserId, reason: ShareStopReason) {
        for video in VideoId::all_of(user) {
            // One that is not on has nothing to announce.
            let _ = self.stop_video(video, reason);
        }
    }

    /// New limits of the videos: the number of webcams counts from the next
    /// one on (F470), the rest is held by the screen task (F474).
    pub(crate) fn set_video_limits(&mut self, limits: VideoLimits) {
        self.webcams.set_limit(limits.webcams_per_channel);
        self.screen.set_limits(limits);
    }

    /// `who` watches this list, already checked, in place of the previous one
    /// (F461). A video absent from their channel is left out without refusal.
    /// Outside voice, only an empty list is accepted.
    pub(crate) fn set_views(
        &mut self,
        who: Participant,
        views: &VideoViews,
    ) -> Result<(), ErrorCode> {
        let Some(channel) = self.seat_channel(who) else {
            return if views.as_slice().is_empty() {
                Ok(())
            } else {
                Err(ErrorCode::InvalidState)
            };
        };
        let present: Vec<VideoView> = views
            .as_slice()
            .iter()
            .filter(|view| self.channel_of_video(VideoId::of(view)) == Some(channel))
            .copied()
            .collect();
        self.views.set(who.user, present.clone());
        self.tell_screen(VoiceEvent::Views(who.user, present));
        Ok(())
    }

    /// The screen task serves this viewer less than they ask, or everything
    /// again (F487): they learn it, and the senders send what it takes.
    pub(crate) fn lower_views(&mut self, lowered: ViewsLowered) {
        let views = lowered.lowered.iter().map(LoweredView::served).collect();
        // At most one per slot: the list is always valid.
        if let Ok(views) = ServedViews::new(views) {
            let served = ServerMessage::Video(VideoEvent::VideoViewsServed { views });
            self.notices.push(Notice::To(lowered.viewer, served));
        }
        self.views.lower(lowered);
    }

    /// Channel where this video is on, if it is.
    fn channel_of_video(&self, video: VideoId) -> Option<ChannelId> {
        match video.kind {
            VideoKind::Share => self.shares.of(video.user).map(|share| share.channel_id),
            VideoKind::Webcam => self.webcams.of(video.user).map(|webcam| webcam.channel_id),
        }
    }

    /// Tells what changed in who watches what: the versions to the senders
    /// (F468), the viewers of each share (F460). After each command, and at
    /// each deadline of `told`.
    pub(crate) fn announce_views(&mut self, now: Instant) {
        self.announce_versions(now);
        for share in self.shares.all() {
            let sharer = share.user_id;
            let watchers = self.views.watchers(sharer);
            if self.told_watchers.update(sharer, &watchers) {
                self.tell_watchers(sharer, share.channel_id, watchers, None);
            }
        }
    }

    /// Tells the senders the versions someone receives, when they change
    /// (F468).
    fn announce_versions(&mut self, now: Instant) {
        let shares = self.shares.all().into_iter();
        let shares = shares.map(|share| VideoId::share(share.user_id));
        let webcams = self.webcams.all().iter();
        let webcams = webcams.map(|webcam| VideoId::webcam(webcam.user_id));
        for video in shares.chain(webcams) {
            let views = &self.views;
            let asked = |version| views.asks_for(video, version);
            if let Some(versions) = self.told.update(video, asked, now) {
                let kind = video.kind;
                let wanted = VideoEvent::VideoVersionsWanted { kind, versions };
                self.notices
                    .push(Notice::To(video.user, ServerMessage::Video(wanted)));
            }
        }
    }

    /// Tells `reader` alone, whose session just received its whole state, who
    /// watches each share (F460): those that nobody watches go without
    /// saying. The registry keeps the lists that are not for them.
    pub(super) fn tell_all_watchers(&mut self, reader: UserId) {
        for share in self.shares.all() {
            let watchers = self.views.watchers(share.user_id);
            if !watchers.is_empty() {
                self.tell_watchers(share.user_id, share.channel_id, watchers, Some(reader));
            }
        }
    }

    fn tell_watchers(
        &mut self,
        sharer: UserId,
        channel: ChannelId,
        watchers: Vec<UserId>,
        reader: Option<UserId>,
    ) {
        let message = ServerMessage::Video(VideoEvent::ShareWatchers {
            user_id: sharer,
            watchers,
        });
        self.notices.push(Notice::Watchers {
            channel,
            sharer,
            reader,
            message,
        });
    }

    /// Presences and videos, for `welcome` and `view_refreshed`.
    pub(crate) fn snapshot(&self) -> VoiceSnapshot {
        VoiceSnapshot {
            states: self.presence.states(self.mutes.set()),
            shares: self.shares.all(),
            webcams: self.webcams.all().to_vec(),
        }
    }
}
