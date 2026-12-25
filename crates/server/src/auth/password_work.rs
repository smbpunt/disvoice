//! The Argon2 computations of a running server, on the blocking pool and a
//! few at a time: a rush of connections waits for its turn instead of taking
//! 19 MiB of memory per connection at once.

use std::sync::Arc;

use disvoice_protocol::ServerPassword;
use tokio::sync::{AcquireError, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinError;

use super::password::{self, PasswordCheck, PasswordDigest, PasswordError};

/// Computations at once.
const PLACES: usize = 4;

/// Runs the password computations, at most [`PLACES`] at once; the others
/// wait, first come first served.
#[derive(Debug)]
pub(crate) struct PasswordWork {
    places: Arc<Semaphore>,
}

impl Default for PasswordWork {
    fn default() -> Self {
        Self {
            places: Arc::new(Semaphore::new(PLACES)),
        }
    }
}

/// A password computation did not end.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PasswordWorkError {
    /// No place will be given any more.
    #[error("password computations closed: {0}")]
    Closed(#[from] AcquireError),
    /// The computation panicked, or the server is stopping.
    #[error("password computation interrupted: {0}")]
    Interrupted(#[from] JoinError),
    /// Argon2 failed.
    #[error(transparent)]
    Hash(#[from] PasswordError),
}

impl PasswordWork {
    /// Checks the provided password against the server hash, once a place is
    /// free. `None` if `left` ended before: nothing was computed. A check
    /// that needs no computation waits for nothing.
    pub(crate) async fn check(
        &self,
        digest: Option<PasswordDigest>,
        given: Option<ServerPassword>,
        left: impl Future<Output = ()>,
    ) -> Result<Option<PasswordCheck>, PasswordWorkError> {
        if digest.is_none() || given.is_none() {
            return Ok(Some(password::check(digest.as_ref(), given.as_ref())));
        }
        let place = tokio::select! {
            // A client already gone gives up a place just freed for it.
            biased;
            () = left => return Ok(None),
            place = self.place() => place?,
        };
        let check = move || password::check(digest.as_ref(), given.as_ref());
        Ok(Some(compute(place, check).await?))
    }

    /// Hashes a password with a random salt, once a place is free.
    pub(crate) async fn hash(
        &self,
        password: ServerPassword,
    ) -> Result<PasswordDigest, PasswordWorkError> {
        let place = self.place().await?;
        Ok(compute(place, move || password::hash(&password)).await??)
    }

    async fn place(&self) -> Result<OwnedSemaphorePermit, AcquireError> {
        Arc::clone(&self.places).acquire_owned().await
    }
}

/// Runs `job` on the blocking pool. It holds `place` until its end, even if
/// nobody waits for its result any more: a computation under way cannot be
/// stopped, and keeps its memory.
async fn compute<R: Send + 'static>(
    place: OwnedSemaphorePermit,
    job: impl FnOnce() -> R + Send + 'static,
) -> Result<R, JoinError> {
    tokio::task::spawn_blocking(move || {
        let _place = place;
        job()
    })
    .await
}

#[cfg(test)]
mod tests;
