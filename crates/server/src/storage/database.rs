//! Thread dedicated to SQLite: Tokio tasks send it functions to
//! run and wait for the response without ever blocking.

use std::path::Path;
use std::sync::mpsc;

use tokio::sync::oneshot;

use super::{SqliteStore, StoreError};

type Job = Box<dyn FnOnce(&mut SqliteStore) + Send>;

/// Asynchronous access to the database, cloneable between tasks.
#[derive(Clone)]
pub(crate) struct Database {
    jobs: mpsc::Sender<Job>,
}

impl Database {
    /// Opens (and migrates) the database, then starts its thread. The thread stops
    /// when the last copy of `Database` disappears.
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        Self::spawn(SqliteStore::open(path)?)
    }

    /// In-memory database on its thread, for tests.
    #[cfg(test)]
    pub(crate) fn in_memory() -> Result<Self, StoreError> {
        Self::spawn(SqliteStore::open_in_memory()?)
    }

    fn spawn(mut store: SqliteStore) -> Result<Self, StoreError> {
        let (jobs, receiver) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("disvoice-db".into())
            .spawn(move || {
                for job in receiver {
                    job(&mut store);
                }
            })
            .map_err(|_| StoreError::Unavailable)?;
        Ok(Self { jobs })
    }

    /// Runs `job` in the database thread and returns its result.
    pub(crate) async fn call<R, F>(&self, job: F) -> Result<R, StoreError>
    where
        R: Send + 'static,
        F: FnOnce(&mut SqliteStore) -> R + Send + 'static,
    {
        let (reply, response) = oneshot::channel();
        let job: Job = Box::new(move |store| {
            // The requester may have given up: the response is then lost.
            let _ = reply.send(job(store));
        });
        self.jobs.send(job).map_err(|_| StoreError::Unavailable)?;
        response.await.map_err(|_| StoreError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::BootstrapStore;

    #[tokio::test]
    async fn runs_jobs_on_the_database_thread() {
        let database = Database::spawn(SqliteStore::open_in_memory().unwrap()).unwrap();
        let initialized = database.call(|store| store.is_initialized()).await.unwrap();
        assert!(!initialized.unwrap());
        let thread = database
            .call(|_| std::thread::current().name().map(str::to_owned))
            .await
            .unwrap();
        assert_eq!(thread.as_deref(), Some("disvoice-db"));
    }
}
