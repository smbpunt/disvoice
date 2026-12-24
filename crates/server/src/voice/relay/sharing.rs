//! Announced screen shares and who watches them (F118, F120, F124, F456,
//! F461, F468): signaling and state. The rules live in `voice::shares`,
//! `voice::views` and `voice::versions`; here, their effects on presence and
//! broadcasts. The screen task, which relays the media,
//! learns each change (`VoiceEvent`).

use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, ServerMessage, ShareAudio, ShareInfo, ShareSource, ShareStopReason,
    UserId, VideoEvent, VideoKind, VideoView, VideoViews,
};

use super::{Notice, Relay};
use crate::voice::VoiceSnapshot;
use crate::voice::presence::Participant;
use crate::voice::screen::VoiceEvent;
use crate::voice::views::VideoId;

impl Relay {
    /// Voice channel of the session of `who`, if they are in one.
    pub(crate) fn seat_channel(
        &self,
        Participant { user, serial }: Participant,
    ) -> Option<ChannelId> {
        self.presence.channel_of_session(user, serial)
    }

    /// Announces the share of `who` in `channel`, where their sharing right
    /// was verified; `invalid_state` if they are no longer there.
    pub(crate) fn start_share(
        &mut self,
        who: Participant,
        channel: ChannelId,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ErrorCode> {
        if self.seat_channel(who) != Some(channel) {
            return Err(ErrorCode::InvalidState);
        }
        let share = self.shares.start(who.user, channel, source, audio)?;
        self.tell_screen(VoiceEvent::ShareStarted(who.user, audio));
        let started = ServerMessage::ShareStarted { share };
        self.notices.push(Notice::Channel(channel, started));
        Ok(())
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

    /// Stops the share of `sharer`; `not_found` if they do not share.
    pub(crate) fn stop_share(
        &mut self,
        sharer: UserId,
        reason: ShareStopReason,
    ) -> Result<(), ErrorCode> {
        let share = self.shares.stop(sharer).ok_or(ErrorCode::NotFound)?;
        let video = VideoId::share(sharer);
        self.views.stopped(video);
        self.told.stopped(video);
        self.tell_screen(VoiceEvent::ShareStopped(sharer));
        self.announce_stop(share, reason);
        Ok(())
    }

    /// Stops the shares of these users, if they still share.
    pub(crate) fn stop_shares(&mut self, sharers: &[UserId], reason: ShareStopReason) {
        for sharer in sharers {
            // A share already stopped in the meantime has nothing to announce.
            let _ = self.stop_share(*sharer, reason);
        }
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
            .filter(|view| self.is_shown(view, channel))
            .copied()
            .collect();
        self.views.set(who.user, present.clone());
        self.tell_screen(VoiceEvent::Views(who.user, present));
        Ok(())
    }

    /// Is the video of this view on in `channel`?
    fn is_shown(&self, view: &VideoView, channel: ChannelId) -> bool {
        match view.kind {
            VideoKind::Share => self
                .shares
                .of(view.user_id)
                .is_some_and(|share| share.channel_id == channel),
            // Nobody has one before T170.
            VideoKind::Webcam => false,
        }
    }

    /// Tells the senders the versions someone receives, when they change
    /// (F468): after each command, and at each deadline of `told`.
    pub(crate) fn announce_versions(&mut self, now: Instant) {
        for share in self.shares.all() {
            let video = VideoId::share(share.user_id);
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

    /// Presences and shares, for `welcome` and `view_refreshed`.
    pub(crate) fn snapshot(&self) -> VoiceSnapshot {
        VoiceSnapshot {
            states: self.presence.states(self.mutes.set()),
            shares: self.shares.all(),
        }
    }

    /// Broadcasts the stop of a share to those who see its channel.
    fn announce_stop(&mut self, share: ShareInfo, reason: ShareStopReason) {
        let stopped = ServerMessage::ShareStopped {
            user_id: share.user_id,
            channel_id: share.channel_id,
            reason,
        };
        self.notices
            .push(Notice::Channel(share.channel_id, stopped));
    }
}
