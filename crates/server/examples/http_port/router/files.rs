//! T76 PROTOTYPE: an upload streamed to a temporary file while computing its
//! SHA-256, deleted unless finished.

use std::io::Write;
use std::path::PathBuf;

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::{Settings, Writer};

/// Chunks queued for the blocking writer: at most this many in flight.
const BLOCKING_QUEUE: usize = 8;

enum Sink {
    Tokio(tokio::fs::File),
    Blocking {
        chunks: mpsc::Sender<Vec<u8>>,
        thread: JoinHandle<std::io::Result<()>>,
    },
}

/// Upload being received.
pub(crate) struct Upload {
    tmp: PathBuf,
    destination: PathBuf,
    sink: Option<Sink>,
    hasher: Sha256,
    pub(crate) received: u64,
    expected: u64,
    finished: bool,
}

/// Opening refused.
pub(crate) enum OpenError {
    /// Already being received or already received.
    Exists,
    Io(#[allow(dead_code)] std::io::Error),
}

impl Upload {
    /// Creates `tmp/<id>.part`; refused if the upload is already in progress
    /// or done.
    pub(crate) async fn create(
        settings: &Settings,
        upload_id: u64,
        expected: u64,
    ) -> Result<Self, OpenError> {
        let tmp = settings.tmp_dir.join(format!("{upload_id}.part"));
        let destination = settings.files_dir.join(upload_id.to_string());
        if tokio::fs::try_exists(&destination).await.unwrap_or(false) {
            return Err(OpenError::Exists);
        }
        let file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .await
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::AlreadyExists => OpenError::Exists,
                _ => OpenError::Io(error),
            })?;
        let sink = match settings.writer {
            Writer::TokioFs => Sink::Tokio(file),
            Writer::Blocking => {
                let mut file = file.into_std().await;
                let (chunks, mut queue) = mpsc::channel::<Vec<u8>>(BLOCKING_QUEUE);
                let thread = tokio::task::spawn_blocking(move || {
                    while let Some(chunk) = queue.blocking_recv() {
                        file.write_all(&chunk)?;
                    }
                    file.flush()
                });
                Sink::Blocking { chunks, thread }
            }
        };
        Ok(Self {
            tmp,
            destination,
            sink: Some(sink),
            hasher: Sha256::new(),
            received: 0,
            expected,
            finished: false,
        })
    }

    /// Appends a chunk; refuses to go beyond the announced size.
    pub(crate) async fn write(&mut self, chunk: &[u8]) -> std::io::Result<()> {
        let length = chunk.len() as u64;
        if self.received + length > self.expected {
            return Err(std::io::Error::other("body longer than announced"));
        }
        self.hasher.update(chunk);
        self.received += length;
        match self.sink.as_mut() {
            Some(Sink::Tokio(file)) => file.write_all(chunk).await,
            Some(Sink::Blocking { chunks, .. }) => chunks
                .send(chunk.to_vec())
                .await
                .map_err(|_| std::io::Error::other("writer stopped")),
            None => Err(std::io::Error::other("upload closed")),
        }
    }

    /// Whole body received: moves the file to its place, returns its SHA-256.
    pub(crate) async fn finish(mut self) -> std::io::Result<String> {
        if self.received != self.expected {
            return Err(std::io::Error::other("body shorter than announced"));
        }
        match self.sink.take() {
            Some(Sink::Tokio(mut file)) => file.flush().await?,
            Some(Sink::Blocking { chunks, thread }) => {
                drop(chunks);
                thread.await.map_err(std::io::Error::other)??;
            }
            None => {}
        }
        tokio::fs::rename(&self.tmp, &self.destination).await?;
        self.finished = true;
        let digest = hex::encode(std::mem::take(&mut self.hasher).finalize());
        tracing::info!(
            "t76: upload stored, {} bytes, sha256 {digest}",
            self.received
        );
        Ok(digest)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        // Close the writer first, then delete off the async task.
        let sink = self.sink.take();
        let tmp = self.tmp.clone();
        let received = self.received;
        tokio::spawn(async move {
            match sink {
                Some(Sink::Blocking { chunks, thread }) => {
                    drop(chunks);
                    let _ = thread.await;
                }
                Some(Sink::Tokio(file)) => drop(file),
                None => {}
            }
            let _ = tokio::fs::remove_file(&tmp).await;
            tracing::info!("t76: incomplete upload deleted after {received} bytes");
        });
    }
}

/// File to serve, opened.
pub(crate) async fn open_file(settings: &Settings, file_id: u64) -> Option<(tokio::fs::File, u64)> {
    let file = tokio::fs::File::open(settings.files_dir.join(file_id.to_string()))
        .await
        .ok()?;
    let length = file.metadata().await.ok()?.len();
    Some((file, length))
}
