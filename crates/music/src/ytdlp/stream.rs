//! One run of `yt-dlp` whose answer is a sound: given as it comes, bounded in
//! time and in silence, and never left behind.

use std::convert::Infallible;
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

/// End of a run, with its place.
type Stopped = (Result<Ended, RunError>, OwnedSemaphorePermit);

/// Runs `launch` and gives its output to `parts`. `place` is held as long as
/// something of it runs, even if the caller gave up in the meantime: that also
/// kills it. It comes back with the end, if there is one, to be dropped once
/// what it says is known: another run may then start.
pub(super) async fn stream(
    launch: Launch,
    limits: StreamLimits,
    place: OwnedSemaphorePermit,
    parts: &mpsc::Sender<SoundPart>,
) -> (Result<Ended, RunError>, Option<OwnedSemaphorePermit>) {
    match follow(launch, limits, place, parts).await {
        Ok((ended, place)) => (ended, Some(place)),
        Err(error) => (Err(error), None),
    }
}

async fn follow(
    launch: Launch,
    limits: StreamLimits,
    place: OwnedSemaphorePermit,
    parts: &mpsc::Sender<SoundPart>,
) -> Result<Stopped, RunError> {
    let interrupted = |_| RunError::Unreadable(io::Error::other("run interrupted"));
    let (ready, started) = oneshot::channel();
    let (end, mut ended) = oneshot::channel();
    // Dropped, it stops the run, which then says what it knows.
    let (patience, exhausted) = oneshot::channel();
    tokio::spawn(watch(launch, limits.duration, place, ready, exhausted, end));
    let stdout = started.await.map_err(interrupted)??;
    if give(stdout, limits.silence, parts).await? {
        // Its output closed, it has nothing more to do.
        if let Ok(ended) = timeout(limits.silence, &mut ended).await {
            return ended.map_err(interrupted);
        }
    }
    drop(patience);
    ended.await.map_err(interrupted)
}

/// Gives the output as it comes; `false` if it stops coming before its end.
async fn give(
    mut stdout: ChildStdout,
    silence: Duration,
    parts: &mpsc::Sender<SoundPart>,
) -> Result<bool, RunError> {
    loop {
        let mut bytes = vec![0; PART_BYTES];
        let Ok(read) = timeout(silence, stdout.read(&mut bytes)).await else {
            return Ok(false);
        };
        let read = read?;
        if read == 0 {
            return Ok(true);
        }
        bytes.truncate(read);
        if parts.send(SoundPart::Bytes(bytes)).await.is_err() {
            return Err(RunError::Unwanted);
        }
    }
}

/// Runs `launch` to its end, for `duration` at most, or until `exhausted` says
/// that it is silent, or nobody waits for `end` any more.
async fn watch(
    launch: Launch,
    duration: Duration,
    place: OwnedSemaphorePermit,
    ready: oneshot::Sender<Result<ChildStdout, RunError>>,
    exhausted: oneshot::Receiver<Infallible>,
    mut end: oneshot::Sender<Stopped>,
) {
    // Sending fails when the caller gave up: `end` says the same.
    let mut process = match Process::start(&launch).await {
        Ok(process) => process,
        Err(error) => {
            let _ = ready.send(Err(RunError::NotStarted(error)));
            return;
        }
    };
    let mut stderr = Vec::new();
    let said = match process.outputs() {
        Ok((stdout, errors)) => {
            let _ = ready.send(Ok(stdout));
            tokio::select! {
                said = timeout(duration, listen(&process, errors, &mut stderr)) => said.ok(),
                _ = exhausted => None,
                () = end.closed() => Some(Err(RunError::Unwanted)),
            }
        }
        Err(error) => Some(Err(error.into())),
    };
    let success = process.finish().await;
    let ended = match said {
        Some(Ok(())) => Ok(Ended {
            success,
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }),
        Some(Err(error)) => Err(error),
        None => Err(RunError::too_long(&stderr)),
    };
    let _ = end.send((ended, place));
}

/// What it says of its errors, to the end of the first process.
async fn listen(
    process: &Process,
    errors: ChildStderr,
    stderr: &mut Vec<u8>,
) -> Result<(), RunError> {
    let end = async {
        process.first_ended().await;
        // A child that stays would keep the outputs open.
        process.kill();
        Ok(())
    };
    tokio::try_join!(bounded(errors, ERROR_BYTES, stderr), end)?;
    Ok(())
}
