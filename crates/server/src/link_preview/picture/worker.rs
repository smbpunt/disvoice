//! Where a picture is decoded (F412 to F414): one decoding at a time on the
//! server, behind a semaphore of one place, on a blocking thread, never in
//! a Tokio task. A panic of a decoder ends its thread's work, not the
//! server: it is an ordinary failure. The downloaded file is erased once
//! the work is done, whatever its outcome (F413); a file left by a stop is
//! erased at the next start, with the temporary folder of the contents
//! (`files::DiskBlobs::prepare`).

use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Semaphore;

use super::decode::{check, decode, reencode};
use super::{Output, PictureError, Usage};

/// A downloaded file waiting to be decoded, erased once dropped: by the
/// decoding when it ran, off the dropping task otherwise (a request
/// abandoned while it waited for its turn).
#[derive(Debug)]
pub(crate) struct Download {
    path: PathBuf,
}

impl Download {
    /// The file at `path`, from now on erased whatever happens.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Its path, the file then erased by the caller.
    fn into_path(mut self) -> PathBuf {
        let path = std::mem::take(&mut self.path);
        // Nothing left to erase here: the path moved out.
        std::mem::forget(self);
        path
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        let path = std::mem::take(&mut self.path);
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    report(tokio::fs::remove_file(&path).await);
                });
            }
            // Outside any runtime, hence outside any Tokio task.
            Err(_) => report(std::fs::remove_file(&path)),
        }
    }
}

/// The file being decoded, erased on its blocking thread when the work is
/// over, a panic included.
struct Erased(PathBuf);

impl Drop for Erased {
    fn drop(&mut self) {
        report(std::fs::remove_file(&self.0));
    }
}

fn report(erased: std::io::Result<()>) {
    match erased {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            tracing::warn!("downloaded picture not erased: {}", error.kind());
        }
        Ok(()) | Err(_) => {}
    }
}

/// Decodes the pictures of the link previews, one at a time.
#[derive(Debug, Clone)]
pub(crate) struct Pictures {
    turn: Arc<Semaphore>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self::new()
    }
}

impl Pictures {
    /// No decoding running yet.
    pub(crate) fn new() -> Self {
        Self {
            turn: Arc::new(Semaphore::new(1)),
        }
    }

    /// The pictures wanted for `usage`, drawn from the downloaded file,
    /// which is erased; waits for the decodings asked before.
    pub(crate) async fn reencode(
        &self,
        download: Download,
        usage: Usage,
    ) -> Result<Output, PictureError> {
        self.run(download, move |path| reencode_file(path, usage))
            .await
    }

    /// Runs `work` on the downloaded file, alone and on a blocking thread,
    /// then erases the file. Its turn is kept until `work` returns, even if
    /// the caller stops waiting.
    pub(super) async fn run<F>(&self, download: Download, work: F) -> Result<Output, PictureError>
    where
        F: FnOnce(&Path) -> Result<Output, PictureError> + Send + 'static,
    {
        // The semaphore is never closed.
        let turn = Arc::clone(&self.turn)
            .acquire_owned()
            .await
            .map_err(|_| PictureError::Crashed)?;
        let file = Erased(download.into_path());
        let task = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let file = file;
            work(&file.0)
        });
        task.await.unwrap_or(Err(PictureError::Crashed))
    }
}

/// The pictures wanted for `usage`, drawn from the file at `path`.
/// Blocking.
fn reencode_file(path: &Path, usage: Usage) -> Result<Output, PictureError> {
    let file = File::open(path).map_err(|error| PictureError::File(error.kind()))?;
    let checked = check(BufReader::new(file))?;
    reencode(decode(checked)?, usage)
}
