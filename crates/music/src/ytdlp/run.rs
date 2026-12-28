//! One run of `yt-dlp` whose answer is a text: bounded in time and in size,
//! and never left behind.

use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::{OwnedSemaphorePermit, oneshot};

use super::process::{Launch, Process};

/// Largest answer, in bytes: a video with all its formats takes less than 1.
const OUTPUT_BYTES: u64 = 8 << 20;

/// Largest error output, in bytes.
pub(super) const ERROR_BYTES: u64 = 256 << 10;

/// What `yt-dlp` said.
#[derive(Debug)]
pub(super) struct Output {
    /// Did it end well?
    pub(super) success: bool,
    /// Answer.
    pub(super) stdout: Vec<u8>,
    /// Warnings and errors.
    pub(super) stderr: String,
}

/// Why there is no answer.
#[derive(Debug, thiserror::Error)]
pub(super) enum RunError {
    /// It does not start.
    #[error("it does not start: {0}")]
    NotStarted(io::Error),
    /// It was too long, and was killed.
    #[error("stopped, too long")]
    TooLong {
        /// What it had said of its errors: it can explain the delay.
        stderr: String,
    },
    /// Nobody wants its answer any more: it was killed.
    #[error("stopped, not wanted any more")]
    Unwanted,
    /// It said too much, and was killed.
    #[error("stopped, output too large")]
    TooLarge,
    /// Its outputs could not be read.
    #[error("unreadable output: {0}")]
    Unreadable(#[from] io::Error),
}

impl RunError {
    pub(super) fn too_long(stderr: &[u8]) -> Self {
        let stderr = String::from_utf8_lossy(stderr).into_owned();
        RunError::TooLong { stderr }
    }
}

/// Runs `launch` for `duration` at most. `permits` are held as long as
/// something of it runs, even if the caller gave up in the meantime: that also
/// kills it. They come back with the answer, to be dropped once what it says is
/// known: another run may then start.
pub(super) async fn run(
    launch: Launch,
    duration: Duration,
    permits: Vec<OwnedSemaphorePermit>,
) -> (Result<Output, RunError>, Vec<OwnedSemaphorePermit>) {
    let (mut answer, answered) = oneshot::channel();
    tokio::spawn(async move {
        let result = match Process::start(&launch).await {
            Ok(mut process) => {
                let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
                let listening = listen(&mut process, &mut stdout, &mut stderr);
                let heard = tokio::select! {
                    heard = tokio::time::timeout(duration, listening) => heard,
                    () = answer.closed() => Ok(Err(RunError::Unwanted)),
                };
                let success = process.finish().await;
                match heard {
                    Ok(Ok(())) => Ok(Output {
                        success,
                        stdout,
                        stderr: String::from_utf8_lossy(&stderr).into_owned(),
                    }),
                    Ok(Err(error)) => Err(error),
                    Err(_) => Err(RunError::too_long(&stderr)),
                }
            }
            Err(error) => Err(RunError::NotStarted(error)),
        };
        // Fails when the caller gave up: the permits are then dropped here.
        let _ = answer.send((result, permits));
    });
    answered.await.unwrap_or_else(|_| {
        let interrupted = io::Error::other("run interrupted");
        (Err(RunError::Unreadable(interrupted)), Vec::new())
    })
}

/// Reads both outputs to the end of the first process.
async fn listen(
    process: &mut Process,
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> Result<(), RunError> {
    let (output, error) = process.outputs()?;
    let end = async {
        process.first_ended().await;
        // A child that stays would keep the outputs open.
        process.kill();
        Ok(())
    };
    tokio::try_join!(
        bounded(output, OUTPUT_BYTES, stdout),
        bounded(error, ERROR_BYTES, stderr),
        end
    )?;
    Ok(())
}

/// Puts everything `from` gives in `read`, or fails beyond `limit` bytes.
/// Abandoned, what was read is there.
pub(super) async fn bounded(
    from: impl AsyncRead + Unpin,
    limit: u64,
    read: &mut Vec<u8>,
) -> Result<(), RunError> {
    let mut from = from.take(limit + 1);
    while from.read_buf(read).await? > 0 {}
    if from.limit() == 0 {
        return Err(RunError::TooLarge);
    }
    Ok(())
}
