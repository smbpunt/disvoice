//! Download of one sound: the WebM given by the extractor, taken apart as it
//! comes, its frames checked and written.

use std::convert::Infallible;
use std::io;
use std::sync::Arc;

use disvoice_protocol::companion::{CompanionFailure, MusicFrame};
use disvoice_protocol::{MAX_MUSIC_FRAMES, MAX_MUSIC_MS, PlaybackDuration, VideoId};
use tokio::sync::{mpsc, oneshot};
use tokio::task::spawn_blocking;

use super::file::{SoundFile, is_full};
use super::reading::Piece;
use super::shelf::{Phase, SoundId};
use super::{Sounds, remove};
use crate::extractor::{Extractor, SoundPart};
use crate::webm::{Demuxer, WebmError};

/// Parts waiting to be written: the extractor waits for the disk.
const PARTS: usize = 4;

/// Download in progress. However it stops, its readers are told.
pub(super) struct Download<E: Extractor> {
    sounds: Arc<Sounds<E>>,
    id: SoundId,
    piece: Arc<Piece>,
    result: Result<(), CompanionFailure>,
}

impl<E: Extractor> Download<E> {
    pub(super) fn new(sounds: Arc<Sounds<E>>, id: SoundId, piece: Arc<Piece>) -> Self {
        Self {
            sounds,
            id,
            piece,
            // Until it is over: stopped or broken in the middle.
            result: Err(CompanionFailure::Internal),
        }
    }

    /// Downloads the sound of `video`, unless `unwanted` says to stop.
    pub(super) async fn run(mut self, video: VideoId, unwanted: oneshot::Receiver<Infallible>) {
        let (parts, received) = mpsc::channel(PARTS);
        let extractor = Arc::clone(&self.sounds.extractor);
        // The first of the two that fails stops the other one.
        let both = async {
            // First of all: without room, YouTube is not asked anything.
            let file = self.make_file(&video).await?;
            tokio::try_join!(extractor.sound(&video, parts), self.write(&file, received))
        };
        let both = tokio::select! {
            both = both => both,
            _ = unwanted => return,
        };
        self.result = both.map(|((), ())| ());
        match self.result {
            Ok(()) => self.sounds.say_full(false),
            Err(reason) => tracing::info!("sound given up: {reason:?}"),
        }
    }

    /// Writes the frames of the parts received, to the last one.
    async fn write(
        &self,
        file: &Arc<SoundFile>,
        mut parts: mpsc::Receiver<SoundPart>,
    ) -> Result<(), CompanionFailure> {
        let mut intake = None;
        while let Some(part) = parts.recv().await {
            match part {
                SoundPart::Start(duration) => intake = Some(self.start(duration)?),
                SoundPart::Bytes(bytes) => {
                    let intake = intake.as_mut().ok_or(CompanionFailure::Internal)?;
                    let frames = intake.take(&bytes)?;
                    self.keep(file, frames).await?;
                }
            }
        }
        intake.ok_or(CompanionFailure::Internal)?.finish()
    }

    async fn make_file(&self, video: &VideoId) -> Result<Arc<SoundFile>, CompanionFailure> {
        let disk = Arc::clone(&self.sounds.disk);
        let folder = self.sounds.folder.clone();
        let (video, id) = (video.clone(), self.id);
        // Stopped here, the file is removed as soon as it is made.
        let made = self.on_disk(move || SoundFile::create(&disk, &folder, &video, id));
        let file = Arc::new(made.await.map_err(|error| self.failed(&error))?);
        let shared = Arc::clone(&file);
        self.piece
            .progress
            .send_modify(|progress| progress.file = Some(shared));
        Ok(file)
    }

    /// The sound comes, or comes again from its first byte: what is already
    /// written stays.
    fn start(&self, duration: PlaybackDuration) -> Result<Intake, CompanionFailure> {
        if duration.get() > MAX_MUSIC_MS {
            return Err(CompanionFailure::TooLong);
        }
        self.piece
            .progress
            .send_modify(|progress| progress.duration = Some(duration));
        Ok(Intake {
            demuxer: Demuxer::new(),
            bytes_left: self.sounds.limits.piece_bytes,
            known: self.piece.progress.borrow().index.frames(),
            frames: 0,
        })
    }

    /// Writes these frames after the others, then says that they are there.
    async fn keep(
        &self,
        file: &Arc<SoundFile>,
        frames: Vec<MusicFrame>,
    ) -> Result<(), CompanionFailure> {
        if frames.is_empty() {
            return Ok(());
        }
        let at = self.piece.progress.borrow().index.bytes();
        let bytes = super::index::encode(&frames);
        let room = self.sounds.shelf().grow(self.id, bytes.len() as u64);
        let full = |_| self.failed(&io::ErrorKind::StorageFull.into());
        remove(room.map_err(full)?).await;
        let file = Arc::clone(file);
        let written = self.on_disk(move || file.write(&bytes, at)).await;
        written.map_err(|error| self.failed(&error))?;
        self.piece.progress.send_modify(|progress| {
            frames.iter().for_each(|frame| progress.index.add(frame));
        });
        Ok(())
    }

    /// Does `work`, which writes. A disk that is full before the bound of the
    /// cache gets a second chance, without the sounds nobody uses.
    async fn on_disk<T: Send + 'static>(
        &self,
        work: impl Fn() -> io::Result<T> + Send + Sync + 'static,
    ) -> io::Result<T> {
        let work = Arc::new(work);
        let once = || {
            let work = Arc::clone(&work);
            spawn_blocking(move || work())
        };
        match once().await.map_err(io::Error::other)? {
            Err(error) if is_full(&error) => {
                let idle = self.sounds.shelf().make_room(u64::MAX);
                remove(idle).await;
                once().await.map_err(io::Error::other)?
            }
            done => done,
        }
    }

    /// Says what the disk refused, to the log and to the admin.
    fn failed(&self, error: &io::Error) -> CompanionFailure {
        tracing::error!("sound not written: {error}");
        if is_full(error) {
            self.sounds.say_full(true);
        }
        CompanionFailure::Internal
    }
}

impl<E: Extractor> Drop for Download<E> {
    fn drop(&mut self) {
        let phase = match self.result {
            Ok(()) => Phase::Complete,
            Err(_) => Phase::Broken,
        };
        self.sounds.shelf().ended(self.id, phase);
        self.sounds.changed.notify_one();
        self.piece
            .progress
            .send_modify(|progress| progress.end = Some(self.result));
    }
}

/// One try at a sound, from its first byte.
struct Intake {
    demuxer: Demuxer,
    /// What it may still weigh.
    bytes_left: u64,
    /// Frames already written by the previous tries.
    known: u64,
    /// Frames seen by this one.
    frames: u64,
}

impl Intake {
    /// New frames these bytes complete.
    fn take(&mut self, bytes: &[u8]) -> Result<Vec<MusicFrame>, CompanionFailure> {
        self.bytes_left = self
            .bytes_left
            .checked_sub(bytes.len() as u64)
            .ok_or(CompanionFailure::TooLong)?;
        let mut frames = Vec::new();
        self.demuxer.push(bytes, &mut frames).map_err(refused)?;
        frames.retain(|_| {
            let place = self.frames;
            self.frames += 1;
            // The duration is rounded: a piece of six hours can have a few
            // frames more.
            (self.known..MAX_MUSIC_FRAMES).contains(&place)
        });
        Ok(frames)
    }

    /// The extractor says that everything is there.
    fn finish(self) -> Result<(), CompanionFailure> {
        self.demuxer.finish().map_err(refused)?;
        if self.frames == 0 {
            return Err(CompanionFailure::UnsupportedAudio);
        }
        if self.frames < self.known {
            return Err(refused(WebmError::Truncated));
        }
        Ok(())
    }
}

fn refused(error: WebmError) -> CompanionFailure {
    tracing::warn!("sound refused: {error}");
    match error {
        WebmError::Truncated => CompanionFailure::YoutubeUnavailable,
        WebmError::Malformed(_)
        | WebmError::NotOpus
        | WebmError::Unsupported(_)
        | WebmError::Frame(_) => CompanionFailure::UnsupportedAudio,
    }
}
