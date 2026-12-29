//! Asks of the voice task to the music program, whichever is connected.

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{BlockLength, MusicFrameIndex, StreamId};
use tokio::sync::mpsc;

use crate::music::sound::SoundAsk;

/// Way to the program, if there is one.
#[derive(Debug, Default)]
pub(super) struct Desk {
    program: Option<mpsc::UnboundedSender<SoundAsk>>,
    /// Number of the last piece opened, whatever the program: none is given
    /// twice.
    last: u32,
}

impl Desk {
    /// From now on, this program is asked; or nobody is.
    pub(super) fn connect(&mut self, program: Option<mpsc::UnboundedSender<SoundAsk>>) {
        self.program = program;
    }

    pub(super) fn is_connected(&self) -> bool {
        self.program.is_some()
    }

    /// Opens a piece; `None` without a program.
    pub(super) fn open(&mut self, video: &VideoId) -> Option<StreamId> {
        let program = self.program.as_ref()?;
        self.last = self.last.checked_add(1)?;
        let stream = StreamId(self.last);
        let video = video.clone();
        if program.send(SoundAsk::Open { stream, video }).is_err() {
            // Its session is over: nobody is left to ask until the next one.
            self.program = None;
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
        if let Some(program) = &self.program {
            // Its session is over: the voice task is about to learn it.
            let _ = program.send(ask);
        }
    }
}
