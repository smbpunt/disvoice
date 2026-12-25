//! Source of a share before the channel sees it: chosen, held for the preview of
//! the launcher, then announced (F448, F486).

use disvoice_protocol::ShareAudio;
use tokio::sync::oneshot;

use super::{ShareDriver, release};
use crate::app::model::{LauncherEvent, ShareEvent};
use crate::media::{PickError, PreparedShare};

impl ShareDriver {
    /// A source chosen is open, or could not be: it takes the place of the
    /// previous one in the preview.
    pub(super) fn opened(
        &mut self,
        generation: u64,
        result: Result<PreparedShare, PickError>,
    ) -> Option<ShareEvent> {
        if generation != self.generation {
            // Choice abandoned in the meantime.
            if let Ok(prepared) = result {
                release(prepared);
            }
            return None;
        }
        let captured = match result {
            Ok(mut prepared) => {
                let mut previous = self.prepared.take();
                if let Some(previous) = &mut previous {
                    // The same source in another quality: its sound goes on.
                    prepared.take_sound(previous);
                }
                let captured = (prepared.source(), prepared.audio());
                self.source_ended = Some(prepared.ended());
                self.prepared = Some(prepared);
                if let Some(previous) = previous {
                    release(previous);
                }
                Ok(captured)
            }
            Err(error) => Err(error),
        };
        Some(ShareEvent::Launcher(LauncherEvent::Opened(captured)))
    }

    /// Abandons the choice in progress: its answer will be ignored.
    fn next_generation(&mut self) {
        self.generation += 1;
        self.picking = None;
    }

    /// New choice of a source: its number, and what tells that it was given
    /// up.
    pub(in crate::app::runtime) fn start_picking(&mut self) -> (u64, oneshot::Receiver<()>) {
        self.next_generation();
        let (picking, abandoned) = oneshot::channel();
        self.picking = Some(picking);
        (self.generation, abandoned)
    }

    /// Drops the source of the launcher and discards the choice in progress.
    pub(in crate::app::runtime) fn discard(&mut self) {
        self.next_generation();
        self.source_ended = None;
        if let Some(prepared) = self.prepared.take() {
            release(prepared);
        }
    }

    /// Drops the source that waits for the `ack` of `start_share`.
    pub(in crate::app::runtime) fn drop_announced(&mut self) {
        if let Some(announced) = self.announced.take() {
            release(announced);
        }
    }

    /// "Share": the source of the launcher waits for the channel, without its
    /// sound if it is not shared (F454).
    pub(in crate::app::runtime) fn announce(&mut self, audio: ShareAudio) {
        self.source_ended = None;
        self.announced = self.prepared.take();
        if let (ShareAudio::Silent, Some(announced)) = (audio, &mut self.announced) {
            announced.mute();
        }
    }
}
