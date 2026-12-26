//! Source of a share before the channel sees it: chosen, held for the preview of
//! the launcher, then announced (F448, F486).

use disvoice_protocol::ShareAudio;
use tokio::sync::oneshot;

use super::{ShareDriver, release};
use crate::app::model::{LauncherEvent, ShareEvent};
use crate::app::runtime::share_exec::media;
use crate::media::{LatestFrame, MediaError, PickError, PreparedShare, SameSource};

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
        self.drop_preview();
    }

    /// Same, what is being chosen going on.
    pub(in crate::app::runtime) fn drop_preview(&mut self) {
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
        let Some(announced) = &mut self.announced else {
            return;
        };
        announced.heard_through(&self.sound);
        if audio == ShareAudio::Silent {
            announced.mute();
        }
    }

    /// The source to capture again: the one of the launcher, otherwise the one
    /// that is shared, its session there or not (F476).
    pub(in crate::app::runtime) fn same_source(&self) -> Option<SameSource> {
        if let Some(prepared) = &self.prepared {
            return prepared.same_source();
        }
        let screen = self.screen.as_ref();
        let shared = screen.and_then(|screen| screen.share.same_source());
        shared.or_else(|| self.paused.as_ref()?.same_source())
    }

    /// The source that waits replaces the one that is shared (F456), its
    /// session there or not.
    pub(in crate::app::runtime) async fn replace_source(&mut self) -> ShareEvent {
        let replaced = match self.announced.take() {
            Some(prepared) => self.share_with(prepared).await,
            None => Err(MediaError::Stopped),
        };
        match replaced {
            Ok(()) => ShareEvent::Changed,
            Err(error) => {
                self.keep_current();
                ShareEvent::ChangeRefused(media(&error))
            }
        }
    }

    /// The change is not made: the source that waited is released, the shared
    /// one goes on. Its end, passed over meanwhile, counts again.
    pub(in crate::app::runtime) fn keep_current(&mut self) {
        self.drop_announced();
        if let Some(screen) = &mut self.screen {
            screen.ended = screen.share.source_ended();
        }
    }

    async fn share_with(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        if let Some(screen) = &mut self.screen
            && screen.share.is_sharing()
        {
            screen.share.replace_source(prepared).await?;
            // The end of the previous one no longer counts.
            screen.ended = screen.share.source_ended();
            return Ok(());
        }
        let paused = self.paused.as_mut().ok_or(MediaError::Stopped)?;
        paused.replace_source(prepared)
    }

    /// Images of my own share, as captured (F459).
    pub(in crate::app::runtime) fn shared_frames(&self) -> Option<LatestFrame> {
        let screen = self.screen.as_ref();
        let sent = screen.and_then(|screen| screen.share.shared_frames());
        sent.or_else(|| self.paused.as_ref()?.shared_frames())
    }
}
