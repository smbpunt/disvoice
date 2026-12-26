//! Pieces of music the server has open: one task each, so that a slow one
//! never holds the others.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{
    BlockLength, CompanionFailure, FromCompanion, MusicBlock, MusicFrameIndex, StreamId,
};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use super::connection::LinkError;
use crate::extractor::Extractor;
use crate::sounds::{Next, Reading, Sounds};

/// Longest wait for the first frame of a piece. Each step of a download has a
/// limit of its own; this one is for the wait for a place, when others already
/// download.
const OPEN_LIMIT: Duration = Duration::from_secs(300);

/// Pieces open at the same time: the current one and the next one of 64
/// channels. Beyond, they fail at once.
const MOST_STREAMS: usize = 128;

/// Reads of a piece on their way to its task, and as many waiting there for
/// frames not downloaded yet. The server keeps 10 s in advance, so asks for 10
/// blocks of a second; those from before a jump stay until they are answered.
const MOST_READS: usize = 128;

/// Messages ready to leave, all pieces together. A slow connection stops the
/// reads of the files there.
const READY: usize = 8;

/// What a piece sends.
#[derive(Debug)]
pub(super) enum Outgoing {
    /// `opened`, `end` or `stream_failed`.
    Text(FromCompanion),
    /// Block of frames, written.
    Block(Vec<u8>),
}

/// Frames asked by the server.
type Wanted = (MusicFrameIndex, BlockLength);

/// Open piece, as the connection sees it. Dropped with the connection, its
/// task ends.
struct Stream {
    reads: mpsc::Sender<Wanted>,
    close: oneshot::Sender<()>,
}

/// The pieces of a connection.
pub(super) struct Streams<E> {
    sounds: Arc<Sounds<E>>,
    open: HashMap<StreamId, Stream>,
    ready: mpsc::Sender<(StreamId, Outgoing)>,
    outgoing: mpsc::Receiver<(StreamId, Outgoing)>,
    /// Failures that come from here, to send first.
    refused: VecDeque<FromCompanion>,
}

impl<E: Extractor> Streams<E> {
    pub(super) fn new(sounds: Arc<Sounds<E>>) -> Self {
        let (ready, outgoing) = mpsc::channel(READY);
        Self {
            sounds,
            open: HashMap::new(),
            ready,
            outgoing,
            refused: VecDeque::new(),
        }
    }

    /// Prepares a piece.
    pub(super) fn open(&mut self, stream: StreamId, video: &VideoId) -> Result<(), LinkError> {
        if self.open.contains_key(&stream) {
            return Err(LinkError::Unexpected);
        }
        if self.open.len() >= MOST_STREAMS {
            self.refuse(stream);
            return Ok(());
        }
        let (reads, wanted) = mpsc::channel(MOST_READS);
        let (close, closed) = oneshot::channel();
        let reading = self.sounds.open(video);
        let ready = self.ready.clone();
        tokio::spawn(play(reading, stream, wanted, closed, ready));
        self.open.insert(stream, Stream { reads, close });
        Ok(())
    }

    /// Asks for frames; those of a piece that is not open any more are
    /// ignored.
    pub(super) fn read(&mut self, stream: StreamId, from: MusicFrameIndex, count: BlockLength) {
        let Some(open) = self.open.get(&stream) else {
            return;
        };
        match open.reads.try_send((from, count)) {
            // Closed: its failure is on its way.
            Ok(()) | Err(TrySendError::Closed(_)) => {}
            Err(TrySendError::Full(_)) => {
                self.close(stream);
                self.refuse(stream);
            }
        }
    }

    /// The server asks for too much.
    fn refuse(&mut self, stream: StreamId) {
        self.refused
            .push_back(failed(stream, CompanionFailure::Internal));
    }

    /// The server does not need this piece any more.
    pub(super) fn close(&mut self, stream: StreamId) {
        if let Some(open) = self.open.remove(&stream) {
            // Fails when its task has already ended.
            let _ = open.close.send(());
        }
    }

    /// Next message of a piece that is still open. Can be abandoned without
    /// losing any.
    pub(super) async fn next(&mut self) -> Outgoing {
        if let Some(refused) = self.refused.pop_front() {
            return Outgoing::Text(refused);
        }
        loop {
            // Never closed: `ready` stays.
            let Some((stream, message)) = self.outgoing.recv().await else {
                return std::future::pending().await;
            };
            if !self.open.contains_key(&stream) {
                continue;
            }
            if matches!(message, Outgoing::Text(FromCompanion::StreamFailed { .. })) {
                self.open.remove(&stream);
            }
            return message;
        }
    }
}

fn failed(stream: StreamId, reason: CompanionFailure) -> FromCompanion {
    FromCompanion::StreamFailed { stream, reason }
}

/// Life of a piece, to its failure, its closing or the end of the connection.
async fn play<E: Extractor>(
    reading: Reading<E>,
    stream: StreamId,
    wanted: mpsc::Receiver<Wanted>,
    closed: oneshot::Receiver<()>,
    ready: mpsc::Sender<(StreamId, Outgoing)>,
) {
    let over = tokio::select! {
        closed = closed => closed.is_ok(),
        reason = answer(&reading, stream, wanted, &ready) => {
            let failed = Outgoing::Text(failed(stream, reason));
            // Fails with the connection.
            let _ = ready.send((stream, failed)).await;
            true
        }
    };
    if over {
        reading.close();
    }
}

/// Next read to answer: the first whose frames are there. One far ahead of the
/// download does not hold the others, those of a jump backward for example.
async fn next_read<E: Extractor>(
    reading: &Reading<E>,
    wanted: &mut mpsc::Receiver<Wanted>,
    waiting: &mut VecDeque<Wanted>,
) -> Wanted {
    let mut growth = reading.growth();
    loop {
        growth.mark_unchanged();
        let here = |(from, count): &Wanted| reading.has(*from, *count);
        let place = waiting.iter().position(here);
        if let Some(read) = place.and_then(|place| waiting.remove(place)) {
            return read;
        }
        tokio::select! {
            read = wanted.recv(), if waiting.len() < MOST_READS => match read {
                Some(read) => waiting.push_back(read),
                // Closed: said by the other channel.
                None => std::future::pending().await,
            },
            // The piece holds the other side: never closed.
            _ = growth.changed() => {}
        }
    }
}

/// Answers the reads, in their order as far as the download allows it; the
/// reason why it cannot any more.
async fn answer<E: Extractor>(
    reading: &Reading<E>,
    stream: StreamId,
    mut wanted: mpsc::Receiver<Wanted>,
    ready: &mpsc::Sender<(StreamId, Outgoing)>,
) -> CompanionFailure {
    let send = async |message| {
        // Fails with the connection.
        let _ = ready.send((stream, message)).await;
    };
    let opened = timeout(OPEN_LIMIT, reading.ready()).await;
    let duration_ms = match opened.unwrap_or(Err(CompanionFailure::Internal)) {
        Ok(duration) => duration,
        Err(reason) => return reason,
    };
    let opened = FromCompanion::Opened {
        stream,
        duration_ms,
    };
    send(Outgoing::Text(opened)).await;
    let mut waiting = VecDeque::new();
    loop {
        let (from, count) = next_read(reading, &mut wanted, &mut waiting).await;
        let (frames, next) = match reading.read(from, count).await {
            Ok(read) => read,
            Err(reason) => return reason,
        };
        if !frames.is_empty() {
            let Ok(block) = MusicBlock::new(stream, from, frames) else {
                return CompanionFailure::Internal;
            };
            send(Outgoing::Block(block.encode())).await;
        }
        match next {
            Next::More => {}
            Next::End(frames) => {
                let end = FromCompanion::End { stream, frames };
                send(Outgoing::Text(end)).await;
            }
            Next::Broken(reason) => return reason,
        }
    }
}
