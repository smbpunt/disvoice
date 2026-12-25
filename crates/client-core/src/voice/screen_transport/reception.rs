//! What each slot receives (F461), without network: the view it has, whether
//! its pictures can be decoded ([`WatchGate`]), and where they go. The list
//! of views says everything, each time; a view that stays keeps its state, so
//! that another version or another sound cuts nothing (F468).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion};

use super::{ReceivedVideo, ViewKey, ViewerRoutes};
use crate::media::share::{FrameVerdict, WatchGate};
use crate::voice::IncomingFrame;

/// A picture that has just arrived.
pub(super) struct Picture {
    pub(super) video: ReceivedVideo,
    /// Nothing was lost since the one before.
    pub(super) contiguous: bool,
    pub(super) keyframe: bool,
}

/// What one slot receives.
struct Reception {
    view: VideoView,
    gate: WatchGate,
    /// `None` until its decoder is open.
    routes: Option<ViewerRoutes>,
    /// A key frame may have arrived before the decoder: to be asked for when it
    /// opens.
    missed: bool,
}

impl Reception {
    fn new(view: VideoView) -> Self {
        Self {
            view,
            gate: WatchGate::default(),
            routes: None,
            missed: false,
        }
    }

    fn is_paused(&self) -> bool {
        self.view.version == ViewVersion::Paused
    }
}

/// Same video, in the same slot, under the same mark?
fn continues(old: &VideoView, new: &VideoView) -> bool {
    let id = |view: &VideoView| (view.mark, view.user_id, view.kind);
    id(old) == id(new)
}

/// What every slot receives. The methods that return a `bool` say whether a
/// key frame must be asked for now.
#[derive(Default)]
pub(super) struct Receptions(BTreeMap<VideoSlot, Reception>);

impl Receptions {
    /// These views and no other, at once: a video that goes away gives its
    /// decoder back, and nothing more arrives of a paused one (F465).
    pub(super) fn follow(&mut self, views: &VideoViews) {
        let views = views.as_slice();
        self.0
            .retain(|slot, _| views.iter().any(|view| view.slot == *slot));
        for view in views {
            match self.0.get_mut(&view.slot) {
                Some(held) if continues(&held.view, view) => {
                    if held.is_paused() && view.version != ViewVersion::Paused {
                        // The server starts again from a key frame (F466).
                        held.gate = WatchGate::default();
                    }
                    held.view = *view;
                }
                Some(_) | None => {
                    self.0.insert(view.slot, Reception::new(*view));
                }
            }
        }
    }

    /// The decoder of this view is open; dropped if the view is gone.
    pub(super) fn plug(
        &mut self,
        (slot, mark): ViewKey,
        routes: ViewerRoutes,
        now: Instant,
    ) -> bool {
        let Some(held) = self.0.get_mut(&slot).filter(|held| held.view.mark == mark) else {
            return false;
        };
        held.routes = Some(routes);
        std::mem::take(&mut held.missed) && !held.is_paused() && held.gate.lost(now)
    }

    /// The decoder of this view could not decode a picture.
    pub(super) fn decode_failed(&mut self, (slot, mark): ViewKey, now: Instant) -> bool {
        let held = self.0.get_mut(&slot);
        held.filter(|held| held.view.mark == mark && !held.is_paused())
            .is_some_and(|held| held.gate.lost(now))
    }

    /// A picture arrived in `slot`, under `mark`: given to its decoder if it
    /// belongs to the view and can be decoded.
    pub(super) fn picture(
        &mut self,
        slot: VideoSlot,
        mark: Option<ViewMark>,
        picture: Picture,
        now: Instant,
    ) -> bool {
        let Some(held) = self.current(slot, mark) else {
            return false;
        };
        let Some(routes) = &held.routes else {
            held.missed = true;
            return false;
        };
        match held
            .gate
            .on_frame(picture.contiguous, picture.keyframe, now)
        {
            // Decoder late: the rest would not decode without this one.
            FrameVerdict::Decode => {
                routes.video.try_send(picture.video).is_err() && held.gate.lost(now)
            }
            FrameVerdict::Skip => false,
            FrameVerdict::SkipAndRequest => true,
        }
    }

    /// A sound frame arrived in `slot`, under `mark`: given to the audio
    /// engine if this view is heard, after its first key frame.
    pub(super) fn sound(
        &mut self,
        slot: VideoSlot,
        mark: Option<ViewMark>,
        rtp_time: u64,
        payload: Arc<[u8]>,
    ) {
        let Some(held) = self.current(slot, mark) else {
            return;
        };
        let Some(routes) = &held.routes else {
            return;
        };
        if held.view.audio == ViewAudio::Off || !held.gate.audio_allowed() {
            return;
        }
        // Audio engine late: the frame is lost.
        let _ = routes.audio.try_send(IncomingFrame {
            user_id: held.view.user_id,
            rtp_time,
            payload,
        });
    }

    /// Slots that still wait for a key frame, once an SDP answer is applied:
    /// what arrived on their track before was lost. One whose decoder is not
    /// open yet will ask when it is: asked for now, the key frame would be
    /// lost too, and the server does not give the next one at once.
    pub(super) fn answered(&mut self, now: Instant) -> Vec<VideoSlot> {
        let mut waiting = Vec::new();
        for (slot, held) in &mut self.0 {
            if held.routes.is_none() {
                held.missed = true;
            } else if !held.is_paused() && held.gate.answered(now) {
                waiting.push(*slot);
            }
        }
        waiting
    }

    /// View of the slot, if what arrives there belongs to it and is wanted.
    fn current(&mut self, slot: VideoSlot, mark: Option<ViewMark>) -> Option<&mut Reception> {
        let held = self.0.get_mut(&slot)?;
        (mark == Some(held.view.mark) && !held.is_paused()).then_some(held)
    }
}

#[cfg(test)]
mod tests;
