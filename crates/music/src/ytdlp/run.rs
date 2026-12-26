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
    TooLong,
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

/// Runs `launch` for `duration` at most. `permits` are given back when
/// nothing of it runs any more, even if the caller gave up in the meantime:
/// that also kills it.
pub(super) async fn run(
    launch: Launch,
    duration: Duration,
    permits: Vec<OwnedSemaphorePermit>,
) -> Result<Output, RunError> {
    let (mut answer, answered) = oneshot::channel();
    tokio::spawn(async move {
        let result = match Process::start(&launch).await {
            Ok(mut process) => {
                let heard = tokio::select! {
                    heard = tokio::time::timeout(duration, listen(&mut process)) => {
                        heard.unwrap_or(Err(RunError::TooLong))
                    }
                    () = answer.closed() => Err(RunError::Unwanted),
                };
                let success = process.finish().await;
                heard.map(|(stdout, stderr)| Output {
                    success,
                    stdout,
                    stderr: String::from_utf8_lossy(&stderr).into_owned(),
                })
            }
            Err(error) => Err(RunError::NotStarted(error)),
        };
        drop(permits);
        // Fails when the caller gave up.
        let _ = answer.send(result);
    });
    answered
        .await
        .unwrap_or_else(|_| Err(RunError::Unreadable(io::Error::other("run interrupted"))))
}

/// Reads both outputs to the end of the first process.
async fn listen(process: &mut Process) -> Result<(Vec<u8>, Vec<u8>), RunError> {
    let (output, error) = process.outputs()?;
    let end = async {
        process.first_ended().await;
        // A child that stays would keep the outputs open.
        process.kill();
        Ok(())
    };
    let (output, error, ()) = tokio::try_join!(
        bounded(output, OUTPUT_BYTES),
        bounded(error, ERROR_BYTES),
        end
    )?;
    Ok((output, error))
}

/// Everything `from` gives, or an error beyond `limit` bytes.
pub(super) async fn bounded(from: impl AsyncRead + Unpin, limit: u64) -> Result<Vec<u8>, RunError> {
    let mut read = Vec::new();
    let size = from.take(limit + 1).read_to_end(&mut read).await?;
    if size as u64 > limit {
        return Err(RunError::TooLarge);
    }
    Ok(read)
}
