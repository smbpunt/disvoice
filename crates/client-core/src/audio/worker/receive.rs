//! What the processing thread takes from the transport: voices, sounds of the
//! watched shares, music.

use std::time::Duration;

use super::Worker;

impl Worker {
    /// Hands everything received so far to the receive chain.
    pub(super) fn receive(&mut self, now: Duration) {
        while let Ok(frame) = self.links.incoming.try_recv() {
            if let Err(error) = self.playback.push(frame, now) {
                tracing::warn!("voice reception: {error}");
            }
        }
        while let Ok(frame) = self.links.share.try_recv() {
            if let Err(error) = self.playback.push_share(frame, now) {
                tracing::warn!("share sound reception: {error}");
            }
        }
        while let Ok(frame) = self.links.music.try_recv() {
            if let Err(error) = self.playback.push_music(frame, now) {
                tracing::warn!("music reception: {error}");
            }
        }
    }
}
