//! What a session asks of the database, its right judged in the very job that
//! does it: nothing is read from what the session knew before, and nothing can
//! change between the judgement and the write. The rules stay in `rights`.

use disvoice_protocol::{ErrorCode, UserId};

use super::dispatch::Caller;
use super::{Context, internal};
use crate::rights::{Denied, Gesture, Met, Powers, Viewer};
use crate::roles::RolesReader;
use crate::storage::{SqliteStore, StoreError};

/// A failure of the storage is logged, and hidden from the client.
impl From<StoreError> for ErrorCode {
    fn from(error: StoreError) -> Self {
        internal(error)
    }
}

impl Context {
    /// Runs `job` on the database thread.
    pub(crate) async fn run<R, E>(
        &self,
        job: impl FnOnce(&mut SqliteStore) -> Result<R, E> + Send + 'static,
    ) -> Result<R, ErrorCode>
    where
        R: Send + 'static,
        E: Into<ErrorCode> + Send + 'static,
    {
        let done = self.database.call(job).await.map_err(internal)?;
        done.map_err(E::into)
    }

    /// Runs `job` if `judge` accepts what `user` may do at that very
    /// moment.
    pub(crate) async fn run_if<R, E>(
        &self,
        user: UserId,
        judge: impl FnOnce(Powers) -> Result<(), Denied> + Send + 'static,
        job: impl FnOnce(&mut SqliteStore) -> Result<R, E> + Send + 'static,
    ) -> Result<R, ErrorCode>
    where
        R: Send + 'static,
        E: Into<ErrorCode>,
    {
        self.run(move |db| {
            judge(db.powers_now(user)?)?;
            job(db).map_err(E::into)
        })
        .await
    }

    /// Runs `job` if `by` may do this to `target` at that very moment (F598):
    /// the ranks of both are those of the instant of the write.
    pub(crate) async fn run_against<R, E>(
        &self,
        (by, target): (UserId, UserId),
        gesture: Gesture,
        job: impl FnOnce(&mut SqliteStore) -> Result<R, E> + Send + 'static,
    ) -> Result<R, ErrorCode>
    where
        R: Send + 'static,
        E: Into<ErrorCode>,
    {
        let met = self.met((by, target)).await?;
        self.run(move |db| {
            db.roles_now()?.act_on(by, (target, met), gesture)?;
            job(db).map_err(E::into)
        })
        .await
    }

    /// How `by` meets `target` in voice, which the registry alone knows: what
    /// decides whether someone who does not see the members sees them (F602).
    pub(crate) async fn met(&self, (by, target): (UserId, UserId)) -> Result<Met, ErrorCode> {
        let company = self.hub.company_of(by).await.map_err(internal)?;
        Ok(company.meets(target))
    }

    /// Refuses what `judge` does not accept of what `user` may do now.
    /// For what is not written in the database, or to refuse before a long
    /// preparation whose write judges again.
    pub(crate) async fn judge(
        &self,
        user: UserId,
        judge: impl FnOnce(Powers) -> Result<(), Denied> + Send + 'static,
    ) -> Result<(), ErrorCode> {
        self.run_if(user, judge, |_| Ok::<_, StoreError>(())).await
    }

    /// Runs `job` with what `caller` may see at that very moment. Their
    /// invitation in a reserved channel (F110) is held by the registry: its
    /// chat is refused to them (`forbidden`) rather than nonexistent.
    pub(crate) async fn run_as<R, E>(
        &self,
        caller: Caller,
        job: impl FnOnce(&mut SqliteStore, Viewer) -> Result<R, E> + Send + 'static,
    ) -> Result<R, ErrorCode>
    where
        R: Send + 'static,
        E: Into<ErrorCode>,
    {
        let user = caller.user_id;
        let session = self.hub.session_of(user).await.map_err(internal)?;
        let guest = session.and_then(|session| session.guest);
        self.run(move |db| {
            let viewer = db.viewer_now(user, guest)?;
            job(db, viewer).map_err(E::into)
        })
        .await
    }
}
