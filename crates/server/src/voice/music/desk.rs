//! Asks of the voice task to the music program, whichever is connected.

use std::time::Duration;

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{BlockLength, MusicFrameIndex, StreamId};
use tokio::sync::mpsc;

use crate::music::sound::{SoundAsk, Supply};

/// Way to the program, if there is one.
#[derive(Debug, Default)]
pub(super) struct Desk {
    /// `None` with a program too, once its session is over: the voice task is
    /// about to learn that it left.
    line: Option<mpsc::UnboundedSender<SoundAsk>>,
    supply: Supply,
    /// Number of the last piece opened, whatever the program: none is given
    /// twice.
    last: u32,
}

impl Desk {
    /// From now on, this program is asked.
    pub(super) fn arrived(
        &mut self,
        line: mpsc::UnboundedSender<SoundAsk>,
        refused_until: Option<Duration>,
    ) {
        self.line = Some(line);
        self.supply = Supply::There { refused_until };
    }

    /// From now on, nobody is.
    pub(super) fn left(&mut self, at: Duration) {
        self.line = None;
        self.supply = Supply::Absent { since: at };
    }

    /// YouTube refuses the address of the program until then, or no longer.
    pub(super) fn refused(&mut self, until: Option<Duration>) {
        match self.supply {
            Supply::Absent { .. } => {}
            Supply::There { .. } => {
                let refused_until = until;
                self.supply = Supply::There { refused_until };
            }
        }
    }

    /// What the program can give for now.
    pub(super) fn supply(&self) -> Supply {
        self.supply
    }

    /// Can a piece that is not there yet be found?
    pub(super) fn finds(&self, now: Duration) -> bool {
        match self.supply {
            Supply::Absent { .. } => false,
            Supply::There { .. } => self.supply.refused_until(now).is_none(),
        }
    }

    pub(super) fn is_connected(&self) -> bool {
        self.line.is_some()
    }

    /// Opens a piece; `None` without a program.
    pub(super) fn open(&mut self, video: &VideoId) -> Option<StreamId> {
        let line = self.line.as_ref()?;
        self.last = self.last.checked_add(1)?;
        let stream = StreamId(self.last);
        let video = video.clone();
        if line.send(SoundAsk::Open { stream, video }).is_err() {
            // Its session is over: nobody is left to ask until the next one.
            self.line = None;
            return None;
        }
        Some(stream)
    }

    /// Asks for `count` frames from this one on.
    pub(super) fn read(&self, stream: StreamId, from: u32, count: u32) {
        let from = MusicFrameIndex::new(from.into());
        let count = BlockLength::new(count.into());
        // Both within their bounds: `Advance` cuts what it asks for.
        if let (Ok(from), Ok(count)) = (from, count) {
            self.ask(SoundAsk::Read {
                stream,
                from,
                count,
            });
        }
    }

    pub(super) fn close(&self, stream: StreamId) {
        self.ask(SoundAsk::Close { stream });
    }

    fn ask(&self, ask: SoundAsk) {
        if let Some(line) = &self.line {
            // Its session is over: the voice task is about to learn it.
            let _ = line.send(ask);
        }
    }
}
