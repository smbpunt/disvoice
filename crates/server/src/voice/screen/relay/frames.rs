//! Path of the frames: which slots receive each picture and each sound.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{ShareAudio, TrackRole, UserId, VideoVersion};

use super::flows::Tracks;
use super::viewer::{Fate, Slot, Viewer};
use super::{Fanout, Target};
use crate::voice::screen::inspect::Contents;
use crate::voice::screen::stream::Stream;
use crate::voice::views::VideoId;

/// What the relay looks at in a picture received from its sender.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FrameInfo {
    /// Size, in bytes.
    pub(crate) bytes: usize,
    /// What its units say.
    pub(crate) contents: Contents,
    /// Nothing is missing since the previous frame of the stream.
    pub(crate) contiguous: bool,
}

impl Fanout {
    /// A picture of `stream` was dropped before it was even presented (the
    /// router is overloaded): a gap in the stream.
    pub(crate) fn picture_missed(&mut self, stream: Stream) {
        self.interrupt(stream);
    }

    /// These targets did not receive the picture of `stream` just relayed
    /// (their task is overloaded): they wait for a key frame, like after any
    /// gap.
    pub(crate) fn undelivered(&mut self, stream: Stream, keyframe: bool, targets: &[Target]) {
        for target in targets {
            if let Some(slot) = self
                .viewers
                .get_mut(&target.viewer)
                .and_then(|viewer| viewer.slot_mut(stream.video))
            {
                slot.undelivered(keyframe);
            }
            self.ask_awaited(target.viewer, target.slot);
        }
    }

    /// Slots to which to relay a picture of `stream` received at `now`. Those
    /// waiting for a key frame receive only it; if some are still waiting for
    /// it, it is requested again. A picture refused by the limits, or a gap in
    /// the stream, puts all those it served back to waiting.
    pub(crate) fn picture(
        &mut self,
        stream: Stream,
        frame: FrameInfo,
        now: Instant,
        targets: &mut Vec<Target>,
    ) {
        targets.clear();
        let keyframe = frame.contents.is_keyframe();
        if let Some(video) = self.videos.get_mut(&stream.video) {
            let meter = &mut video.flow_mut(stream.version).meter;
            meter.count(frame.bytes, keyframe, now);
        }
        if !frame.contiguous && !keyframe {
            self.interrupt(stream);
            return;
        }
        let still_waiting = self.takers(stream, keyframe, targets);
        let Some(video) = self.videos.get_mut(&stream.video) else {
            return;
        };
        let flow = video.flow_mut(stream.version);
        if !targets.is_empty()
            && let Err(refusal) = flow.gate.admit(&frame.contents, frame.bytes, now)
        {
            tracing::debug!("frame of {stream:?} not relayed: {refusal}");
            targets.clear();
            self.interrupt(stream);
            return;
        }
        if still_waiting {
            flow.keyframes.ask();
        }
        if keyframe {
            flow.keyframes.keyframe_arrived();
            self.keyframe_relayed(stream, targets);
        }
    }

    /// Slots that take this picture of `stream`; returns whether others wait
    /// for a key frame.
    fn takers(&self, stream: Stream, keyframe: bool, targets: &mut Vec<Target>) -> bool {
        let Some(video) = self.videos.get(&stream.video) else {
            return false;
        };
        let mut still_waiting = false;
        for user in &video.viewers {
            let Some(slot) = ready_slot(&self.viewers, &self.tracks, *user, stream.video) else {
                continue;
            };
            match slot.fate(stream.version, keyframe) {
                Fate::Relayed => targets.push(slot.target(*user)),
                Fate::Waiting => still_waiting = true,
                Fate::Ignored => {}
            }
        }
        still_waiting
    }

    fn keyframe_relayed(&mut self, stream: Stream, targets: &[Target]) {
        for target in targets {
            if let Some(slot) = self
                .viewers
                .get_mut(&target.viewer)
                .and_then(|viewer| viewer.slot_mut(stream.video))
            {
                slot.keyframe_relayed(stream.version);
            }
        }
    }

    /// Gap in `stream`: all the slots it served wait for a key frame,
    /// requested if a slot that can receive it waits for this version.
    pub(super) fn interrupt(&mut self, stream: Stream) {
        let Some(video) = self.videos.get_mut(&stream.video) else {
            return;
        };
        let mut awaited = false;
        for user in &video.viewers {
            let Some(slot) = self
                .viewers
                .get_mut(user)
                .and_then(|viewer| viewer.slot_mut(stream.video))
            else {
                continue;
            };
            if slot.serving() == Some(stream.version) {
                slot.interrupt();
            }
            let track = TrackRole::View {
                slot: slot.view.slot,
            };
            awaited |= slot.awaited() == Some(stream.version) && self.tracks.has(*user, track);
        }
        if awaited {
            video.flow_mut(stream.version).keyframes.ask();
        }
    }

    /// Slots to which to relay a sound frame of `sharer`, of `bytes` bytes
    /// received at `now`: only if the share was announced with its sound
    /// (F122), to those who want it and already received a picture. The
    /// relayed sound counts once in the caps, with the full version if it is
    /// served, otherwise with the light one, without ever being refused: it
    /// is bounded separately (size and pace).
    pub(crate) fn sound(
        &mut self,
        sharer: UserId,
        bytes: usize,
        now: Instant,
        targets: &mut Vec<Target>,
    ) {
        targets.clear();
        let id = VideoId::share(sharer);
        let Some(video) = self.videos.get_mut(&id) else {
            return;
        };
        if video.audio != ShareAudio::WithAudio {
            return;
        }
        let mut version = VideoVersion::Light;
        for user in &video.viewers {
            let Some(slot) = ready_slot(&self.viewers, &self.tracks, *user, id) else {
                continue;
            };
            if slot.sounds_with() == Some(VideoVersion::Full) {
                version = VideoVersion::Full;
            }
            let track = TrackRole::ViewAudio {
                slot: slot.view.slot,
            };
            if slot.hears() && self.tracks.has(*user, track) {
                targets.push(slot.target(*user));
            }
        }
        if !targets.is_empty() {
            video.flow_mut(version).gate.charge(bytes, now);
        }
    }
}

/// Slot where `user` watches `video`, if its track can receive a picture.
fn ready_slot<'a>(
    viewers: &'a HashMap<UserId, Viewer>,
    tracks: &Tracks,
    user: UserId,
    video: VideoId,
) -> Option<&'a Slot> {
    let slot = viewers.get(&user)?.slot(video)?;
    let role = TrackRole::View {
        slot: slot.view.slot,
    };
    tracks.has(user, role).then_some(slot)
}
