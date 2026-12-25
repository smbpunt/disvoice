//! Thread dedicated to SQLite: Tokio tasks send it functions to
//! run and wait for the response without ever blocking.

use std::path::Path;
use std::sync::mpsc;

use tokio::sync::oneshot;

use super::{SqliteStore, StoreError};

/// What the thread is asked.
enum Job {
    /// To run a function on the database.
    Run(Box<dyn FnOnce(&mut SqliteStore) + Send>),
    /// To close the database, then to say so.
    Close(oneshot::Sender<()>),
}

/// Asynchronous access to the database, cloneable between tasks.
#[derive(Clone)]
pub(crate) struct Database {
    jobs: mpsc::Sender<Job>,
}

impl Database {
    /// Opens (and migrates) the database, then starts its thread. The thread stops
    /// at [`close`](Self::close), or when the last copy of `Database`
    /// disappears.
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
                    match job {
                        Job::Run(job) => job(&mut store),
                        Job::Close(closed) => {
                            drop(store);
                            // The requester may have given up.
                            let _ = closed.send(());
                            return;
                        }
                    }
                }
            })
            .map_err(|_| StoreError::Unavailable)?;
        Ok(Self { jobs })
    }

    /// Closes the database once the jobs already asked are done: on return,
    /// its files are at rest, whole, and SQLite has removed its own (`-wal`,
    /// `-shm`). The other copies of `Database` then get
    /// [`StoreError::Unavailable`].
    pub(crate) async fn close(&self) {
        let (closed, done) = oneshot::channel();
        // Failure: the thread stopped, with the database.
        if self.jobs.send(Job::Close(closed)).is_ok() {
            let _ = done.await;
        }
    }

    /// Runs `job` in the database thread and returns its result.
    pub(crate) async fn call<R, F>(&self, job: F) -> Result<R, StoreError>
    where
        R: Send + 'static,
        F: FnOnce(&mut SqliteStore) -> R + Send + 'static,
    {
        let (reply, response) = oneshot::channel();
        let job = Job::Run(Box::new(move |store| {
            // The requester may have given up: the response is then lost.
            let _ = reply.send(job(store));
        }));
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

    /// The jobs asked before are done, the files of SQLite are gone, and a
    /// copy that outlives the closing is refused.
    #[tokio::test]
    async fn a_closed_database_leaves_only_its_file() {
        let data = tempfile::tempdir().unwrap();
        let database = Database::open(&data.path().join("base.sqlite")).unwrap();
        let files = || {
            let entries = std::fs::read_dir(data.path()).unwrap();
            entries.map(|e| e.unwrap().file_name()).collect::<Vec<_>>()
        };
        let other = database.clone();
        let asked = other.call(|store| store.is_initialized());
        let (asked, ()) = tokio::join!(asked, async {
            assert!(files().len() > 1, "{:?}", files());
            database.close().await;
            assert_eq!(files(), ["base.sqlite"]);
        });
        assert!(!asked.unwrap().unwrap());
        let refused = other.call(|store| store.is_initialized()).await;
        assert!(matches!(refused, Err(StoreError::Unavailable)));
        database.close().await;
    }
}
