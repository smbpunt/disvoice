//! Reading of a sound by blocks, while it downloads or afterwards.

use std::io;
use std::sync::Arc;

use disvoice_protocol::PlaybackDuration;
use disvoice_protocol::companion::{BlockLength, CompanionFailure, MusicFrame, MusicFrameIndex};
use tokio::sync::watch;
use tokio::task::spawn_blocking;

use super::Sounds;
use super::file::SoundFile;
use super::index::FrameIndex;
use super::shelf::{Leave, SoundId};
use crate::extractor::Extractor;
use crate::ytdlp::delay;

/// How far a download is. What it says is already in the file.
#[derive(Default)]
pub(crate) struct Progress {
    /// Duration of the piece, once known.
    pub(super) duration: Option<PlaybackDuration>,
    /// Its file, once made.
    pub(super) file: Option<Arc<SoundFile>>,
    /// Frames in the file.
    pub(super) index: FrameIndex,
    /// How the download ended.
    pub(super) end: Option<Result<(), CompanionFailure>>,
}

impl Progress {
    /// Are the frames up to `end` there, or known to be missing? One more is
    /// needed to know that `end` is not the end of the piece.
    fn has(&self, end: u64) -> bool {
        self.index.frames() > end || self.end.is_some()
    }
}

/// Sound shared by its download and its readers.
#[derive(Default)]
pub(super) struct Piece {
    pub(super) progress: watch::Sender<Progress>,
}

/// What comes after the frames of a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// Other frames.
    More,
    /// Nothing: the piece has this many frames.
    End(MusicFrameIndex),
    /// Nothing: the piece could not be had whole.
    Broken(CompanionFailure),
}

/// Use of a sound. As long as it lasts, the sound is not removed. Dropped, it
/// counts as lost with the connection; see [`Reading::close`].
pub(crate) struct Reading<E: Extractor> {
    sounds: Arc<Sounds<E>>,
    id: SoundId,
    piece: Arc<Piece>,
    leave: Leave,
}

impl<E: Extractor> Reading<E> {
    pub(super) fn new(sounds: Arc<Sounds<E>>, id: SoundId, piece: Arc<Piece>) -> Self {
        Self {
            sounds,
            id,
            piece,
            leave: Leave::Lost,
        }
    }

    /// The server does not need it any more: a download that nobody else
    /// wants stops at once.
    pub(crate) fn close(mut self) {
        self.leave = Leave::Closed;
    }

    /// Waits for the first frame; the duration of the piece.
    pub(crate) async fn ready(&self) -> Result<PlaybackDuration, CompanionFailure> {
        let mut progress = self.piece.progress.subscribe();
        let progress = progress
            .wait_for(|now| now.index.frames() > 0 || now.end.is_some())
            .await
            .map_err(|_| CompanionFailure::Internal)?;
        match (progress.duration, progress.end) {
            (Some(duration), _) if progress.index.frames() > 0 => Ok(duration),
            (_, Some(Err(reason))) => Err(self.told_now(reason)),
            (_, Some(Ok(())) | None) => Err(CompanionFailure::Internal),
        }
    }

    /// Why the piece is broken, as it is true now: the reader can come to what
    /// is missing long after YouTube refused it.
    fn told_now(&self, reason: CompanionFailure) -> CompanionFailure {
        match reason {
            CompanionFailure::AddressRefused { .. } => CompanionFailure::AddressRefused {
                retry_in_ms: self.sounds.extractor.refusal().left().unwrap_or(delay(1)),
            },
            CompanionFailure::NotFound
            | CompanionFailure::NotPlayable
            | CompanionFailure::Live
            | CompanionFailure::AdultsOnly
            | CompanionFailure::TooLong
            | CompanionFailure::UnsupportedAudio
            | CompanionFailure::YoutubeUnavailable
            | CompanionFailure::Internal => reason,
        }
    }

    /// Can this read be answered without waiting?
    pub(crate) fn has(&self, from: MusicFrameIndex, count: BlockLength) -> bool {
        let progress = self.piece.progress.borrow();
        progress.has(from.get() + count.get())
    }

    /// Changes each time more of the piece is there, and when it ends.
    pub(crate) fn growth(&self) -> watch::Receiver<Progress> {
        self.piece.progress.subscribe()
    }

    /// Frames from `from`, `count` of them unless the piece ends before, and
    /// what comes next. Waits for them if they are not there yet.
    pub(crate) async fn read(
        &self,
        from: MusicFrameIndex,
        count: BlockLength,
    ) -> Result<(Vec<MusicFrame>, Next), CompanionFailure> {
        const INTERNAL: CompanionFailure = CompanionFailure::Internal;
        let wanted = from.get()..from.get() + count.get();
        let mut progress = self.piece.progress.subscribe();
        let (file, span, next) = {
            let now = progress
                .wait_for(|now| now.has(wanted.end))
                .await
                .map_err(|_| INTERNAL)?;
            let frames = now.index.frames();
            let next = match now.end {
                _ if frames > wanted.end => Next::More,
                Some(Ok(())) => Next::End(MusicFrameIndex::new(frames).map_err(|_| INTERNAL)?),
                Some(Err(reason)) => Next::Broken(self.told_now(reason)),
                None => return Err(INTERNAL),
            };
            (now.file.clone(), now.index.span(wanted), next)
        };
        if span.count == 0 {
            return Ok((Vec::new(), next));
        }
        let file = file.ok_or(INTERNAL)?;
        let read = spawn_blocking(move || file.read(span)).await;
        let frames = read.map_err(io::Error::other).flatten().map_err(|error| {
            tracing::error!("sound not read: {error}");
            INTERNAL
        })?;
        Ok((frames, next))
    }
}

impl<E: Extractor> Drop for Reading<E> {
    fn drop(&mut self) {
        self.sounds.leave(self.id, self.leave);
    }
}
