//! Senders to viewers (F120, F125, F461, F468, F470): pure logic, without
//! network. Which slot receives which frame, when to request a key frame,
//! and what the limits let through (`limits`). Everything is per stream, that is
//! per version of a video.
//!
//! - A slot receives nothing as long as its tracks are not ready
//!   (session connected, line negotiated); it starts with a key
//!   frame, and the share's sound is relayed to it only afterwards. The sound
//!   goes with the view: neither a gap in the picture nor a change of version
//!   cuts it.
//! - A slot that changes version keeps receiving the previous one until the
//!   key frame of the new one.
//! - A key frame is requested when a slot starts waiting for one (view
//!   added or resumed, version changed, track ready), and again at each
//!   frame of the stream as long as one waits, at the pace of the limiter. A
//!   picture lost on the way to a viewer (PLI) also asks for one, but not
//!   more often than their own limit.
//! - A gap in the flow (frame refused by the limits, or gap in what
//!   the sender sent) puts all the slots served by the stream back to
//!   waiting for a key frame, and requests it: none receives a frame
//!   it could not decode. Likewise when the sender's session
//!   is reopened.
//! - The limits count what is relayed: a frame that nobody can
//!   receive does not wear it down, so that an awaited key frame finds room there.
//! - A viewer whose link is too slow is served less than they ask, alone
//!   (`adapt`, F487): their slots change version like on their own request.

mod adapt;
mod flows;
mod frames;
mod viewer;

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, ShareAudio, TrackRole, UserId, VideoLimits, VideoSlot, VideoVersion, VideoView,
};

use super::estimate::Estimates;
use super::stream::Stream;
use crate::voice::views::VideoId;
use adapt::Adapted;
use flows::{Tracks, Video};
pub(crate) use frames::FrameInfo;
pub(crate) use viewer::Target;
use viewer::Viewer;

/// Relayed videos and their viewers.
#[derive(Debug)]
pub(crate) struct Fanout {
    videos: HashMap<VideoId, Video>,
    viewers: HashMap<UserId, Viewer>,
    tracks: Tracks,
    limits: VideoLimits,
    /// Videos started so far.
    started: u64,
    /// Next look at the links of the viewers.
    next_fit: Option<Instant>,
    /// What this calls for, not taken yet.
    adapted: Adapted,
}

impl Fanout {
    /// No video; those to come are held within these limits.
    pub(crate) fn new(limits: VideoLimits) -> Self {
        Self {
            videos: HashMap::new(),
            viewers: HashMap::new(),
            tracks: Tracks::default(),
            limits,
            started: 0,
            next_fit: None,
            adapted: Adapted::default(),
        }
    }

    /// New limits, applied live to all videos.
    pub(crate) fn set_limits(&mut self, limits: VideoLimits, now: Instant) {
        self.limits = limits;
        for (id, video) in &mut self.videos {
            video.set_limits(id.kind, &limits, now);
        }
    }

    /// `sharer` starts sharing, with or without sound.
    pub(crate) fn start_share(&mut self, sharer: UserId, audio: ShareAudio, now: Instant) {
        self.start(VideoId::share(sharer), audio, now);
    }

    /// `user` turns their webcam on (F470), which never has any sound.
    pub(crate) fn start_webcam(&mut self, user: UserId, now: Instant) {
        self.start(VideoId::webcam(user), ShareAudio::Silent, now);
    }

    fn start(&mut self, id: VideoId, audio: ShareAudio, now: Instant) {
        self.started += 1;
        let video = Video::new(id.kind, audio, self.started, &self.limits, now);
        self.videos.insert(id, video);
    }

    /// The share of `sharer` now has this sound (F456); its picture goes on,
    /// whatever its source, whose bitrate is to be measured again.
    pub(crate) fn update_share(&mut self, sharer: UserId, audio: ShareAudio) {
        if let Some(video) = self.videos.get_mut(&VideoId::share(sharer)) {
            video.audio = audio;
            video.forget_weights();
        }
    }

    /// This video stops: nobody watches it any more.
    pub(crate) fn stop(&mut self, id: VideoId) {
        let Some(video) = self.videos.remove(&id) else {
            return;
        };
        for user in video.viewers {
            if let Some(viewer) = self.viewers.get_mut(&user) {
                viewer.slots.retain(|slot| VideoId::of(&slot.view) != id);
            }
            self.fit(user, None);
        }
    }

    /// `user` watches this list, and nothing else. What did not change goes
    /// on without a gap; the rest waits for its key frame, requested at once.
    pub(crate) fn set_views(&mut self, user: UserId, views: &[VideoView]) {
        let known: Vec<VideoView> = views
            .iter()
            .filter(|view| self.videos.contains_key(&VideoId::of(view)))
            .copied()
            .collect();
        for (id, video) in &mut self.videos {
            let watched = known.iter().any(|view| VideoId::of(view) == *id);
            if !watched {
                video.viewers.retain(|viewer| *viewer != user);
            } else if !video.viewers.contains(&user) {
                video.viewers.push(user);
            }
        }
        // Kept without views: the limit of their losses goes on.
        self.viewers.entry(user).or_default().set_views(&known);
        self.fit(user, None);
        for view in &known {
            self.ask_awaited(user, view.slot);
        }
    }

    /// `user` leaves voice: their videos stop, they no longer watch and
    /// their session closes.
    pub(crate) fn left(&mut self, user: UserId) {
        for video in VideoId::all_of(user) {
            self.stop(video);
        }
        self.set_views(user, &[]);
        self.viewers.remove(&user);
        self.tracks.replace(user, Vec::new());
    }

    /// Does `user` send or watch something, even paused?
    pub(crate) fn has_use(&self, user: UserId) -> bool {
        VideoId::all_of(user)
            .iter()
            .any(|video| self.videos.contains_key(video))
            || self
                .viewers
                .get(&user)
                .is_some_and(|viewer| !viewer.slots.is_empty())
    }

    /// The session of `user` can now carry these tracks, and no other: none
    /// if it is closed. A track that opens starts from nothing: a slot waits
    /// for a key frame, a stream makes all those it served wait for one.
    pub(crate) fn set_tracks(&mut self, user: UserId, roles: Vec<TrackRole>) {
        let before = self.tracks.replace(user, roles.clone());
        if let Some(viewer) = self.viewers.get_mut(&user) {
            // A new session knows nothing of its link, nor of what to look for.
            if roles.is_empty() {
                viewer.estimates = Estimates::default();
            }
            viewer.desired = None;
            self.fit(user, None);
        }
        for role in &before {
            if let (TrackRole::View { slot }, false) = (role, roles.contains(role)) {
                self.restart(user, *slot);
            }
        }
        for role in roles.into_iter().filter(|role| !before.contains(role)) {
            if let TrackRole::View { slot } = role {
                self.restart(user, slot);
                self.ask_awaited(user, slot);
            }
        }
        let opened = |role| !before.contains(&role) && self.tracks.has(user, role);
        let streams: Vec<Stream> = self
            .streams_of(user)
            .filter(|stream| opened(stream.role()))
            .collect();
        for stream in streams {
            self.interrupt(stream);
        }
    }

    /// Streams of the videos of `user`.
    fn streams_of(&self, user: UserId) -> impl Iterator<Item = Stream> + '_ {
        self.videos
            .iter()
            .filter(move |(video, _)| video.user == user)
            .flat_map(|(video, state)| {
                state.flows().map(|(version, _)| Stream {
                    video: *video,
                    version,
                })
            })
    }

    fn restart(&mut self, user: UserId, slot: VideoSlot) {
        if let Some(slot) = self
            .viewers
            .get_mut(&user)
            .and_then(|viewer| viewer.at_mut(slot))
        {
            slot.restart();
        }
    }

    /// Requests the key frame that this slot waits for, if its track can
    /// receive it.
    fn ask_awaited(&mut self, user: UserId, slot: VideoSlot) {
        if !self.tracks.has(user, TrackRole::View { slot }) {
            return;
        }
        let awaited = self
            .viewers
            .get_mut(&user)
            .and_then(|viewer| viewer.at_mut(slot))
            .and_then(|slot| Some((VideoId::of(&slot.view), slot.awaited()?)));
        if let Some((video, version)) = awaited {
            self.ask(video, version);
        }
    }

    fn ask(&mut self, video: VideoId, version: VideoVersion) {
        if let Some(video) = self.videos.get_mut(&video) {
            video.flow_mut(version).keyframes.ask();
        }
    }

    /// `user` signals a picture lost on this slot (PLI or FIR). Theirs is
    /// the loss: its key frame waits for their own limit.
    pub(crate) fn picture_lost(&mut self, user: UserId, slot: VideoSlot) {
        let awaited = self
            .viewers
            .get_mut(&user)
            .and_then(|viewer| viewer.picture_lost(slot));
        if let Some((video, version)) = awaited {
            self.ask(video, version);
        }
    }

    /// Streams to whose sender to request a key frame at `now`: the requests
    /// count as gone. One that the session of the sender cannot receive is
    /// abandoned; the next picture of the stream will redo it.
    pub(crate) fn take_keyframe_requests(&mut self, now: Instant, due: &mut Vec<Stream>) {
        due.clear();
        self.grant_losses(now);
        for (id, video) in &mut self.videos {
            for version in [VideoVersion::Full, VideoVersion::Light] {
                let keyframes = &mut video.flow_mut(version).keyframes;
                if !keyframes.is_due(now) {
                    continue;
                }
                let stream = Stream {
                    video: *id,
                    version,
                };
                if self.tracks.has(id.user, stream.role()) {
                    keyframes.sent(now);
                    due.push(stream);
                } else {
                    keyframes.cancel();
                }
            }
        }
    }

    /// Turns the losses of the viewers into requests, within the limit of
    /// each.
    fn grant_losses(&mut self, now: Instant) {
        for viewer in self.viewers.values_mut() {
            for (id, version) in viewer.granted_losses(now) {
                if let Some(video) = self.videos.get_mut(&id) {
                    video.flow_mut(version).keyframes.ask();
                }
            }
        }
    }

    /// Next key frame request waiting for the end of an interval, after
    /// `now`, or next look at the links of the viewers.
    pub(crate) fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let requests = self
            .videos
            .values()
            .flat_map(Video::flows)
            .filter_map(|(_, flow)| flow.keyframes.deadline(now));
        let losses = self
            .viewers
            .values()
            .filter(|viewer| viewer.has_lost())
            .filter_map(|viewer| viewer.losses.deadline(now));
        requests.chain(losses).chain(self.fit_deadline(now)).min()
    }
}

/// Can WebSocket session `serial` open (or renegotiate) the
/// `screen` session? Only if it is the one that occupies the seat in
/// voice (`seat`), and if the user sends or watches a video (`in_use`).
pub(crate) fn may_open(seat: Option<u64>, serial: u64, in_use: bool) -> Result<(), ErrorCode> {
    if seat == Some(serial) && in_use {
        Ok(())
    } else {
        Err(ErrorCode::InvalidState)
    }
}

#[cfg(test)]
mod tests;
