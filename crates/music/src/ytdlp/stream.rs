//! One run of `yt-dlp` whose answer is a sound: given as it comes, bounded in
//! time and in silence, and never left behind.

use std::io;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::{ChildStderr, ChildStdout};
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot};
use tokio::time::timeout;

use super::process::{Launch, Process};
use super::run::{ERROR_BYTES, RunError, bounded};
use crate::extractor::SoundPart;

/// Largest part given at once, in bytes.
const PART_BYTES: usize = 32 << 10;

/// Bounds of the run.
#[derive(Debug, Clone, Copy)]
pub(super) struct StreamLimits {
    /// Longest duration.
    pub(super) duration: Duration,
    /// Longest time without a byte.
    pub(super) silence: Duration,
}

/// End of a run.
#[derive(Debug)]
pub(super) struct Ended {
    /// Did it end well? Then everything was given.
    pub(super) success: bool,
    /// Warnings and errors.
    pub(super) stderr: String,
}

/// Runs `launch` and gives its output to `parts`. `place` is given back when
/// nothing of it runs any more, even if the caller gave up in the meantime:
/// that also kills it.
pub(super) async fn stream(
    launch: Launch,
    limits: StreamLimits,
    place: OwnedSemaphorePermit,
    parts: &mpsc::Sender<SoundPart>,
) -> Result<Ended, RunError> {
    let interrupted = |_| RunError::Unreadable(io::Error::other("run interrupted"));
    let (ready, started) = oneshot::channel();
    let (end, ended) = oneshot::channel();
    tokio::spawn(async move {
        watch(launch, limits.duration, ready, end).await;
        drop(place);
    });
    let mut stdout = started.await.map_err(interrupted)??;
    loop {
        let mut bytes = vec![0; PART_BYTES];
        let read = timeout(limits.silence, stdout.read(&mut bytes)).await;
        let read = read.map_err(|_| RunError::TooLong)??;
        if read == 0 {
            break;
        }
        bytes.truncate(read);
        if parts.send(SoundPart::Bytes(bytes)).await.is_err() {
            return Err(RunError::Unwanted);
        }
    }
    // Its output closed, it has nothing more to do.
    let ended = timeout(limits.silence, ended).await;
    ended.map_err(|_| RunError::TooLong)?.map_err(interrupted)?
}

/// Runs `launch` to its end, or until nobody waits for `end` any more.
async fn watch(
    launch: Launch,
    duration: Duration,
    ready: oneshot::Sender<Result<ChildStdout, RunError>>,
    mut end: oneshot::Sender<Result<Ended, RunError>>,
) {
    // Sending fails when the caller gave up: `end` says the same.
    let mut process = match Process::start(&launch).await {
        Ok(process) => process,
        Err(error) => {
            let _ = ready.send(Err(RunError::NotStarted(error)));
            return;
        }
    };
    let said = match process.outputs() {
        Ok((stdout, stderr)) => {
            let _ = ready.send(Ok(stdout));
            tokio::select! {
                said = timeout(duration, listen(&process, stderr)) => {
                    said.unwrap_or(Err(RunError::TooLong))
                }
                () = end.closed() => Err(RunError::Unwanted),
            }
        }
        Err(error) => Err(error.into()),
    };
    let success = process.finish().await;
    let _ = end.send(said.map(|stderr| Ended {
        success,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    }));
}

/// What it says of its errors, to the end of the first process.
async fn listen(process: &Process, stderr: ChildStderr) -> Result<Vec<u8>, RunError> {
    let end = async {
        process.first_ended().await;
        // A child that stays would keep the outputs open.
        process.kill();
        Ok(())
    };
    let (said, ()) = tokio::try_join!(bounded(stderr, ERROR_BYTES), end)?;
    Ok(said)
}
