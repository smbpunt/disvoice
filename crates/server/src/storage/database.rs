//! Thread dedicated to SQLite: Tokio tasks send it functions to
//! run and wait for the response without ever blocking.

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};

use disvoice_protocol::Timestamp;
use tokio::sync::oneshot;

use super::publication::{Publisher, RightsFollower};
use super::{SqliteStore, StoreError};
use crate::files::UploadCuts;

/// What remains to do once the rights changed by a job are published, or could
/// not be: to answer whoever asked for it.
type Answer = Box<dyn FnOnce(Result<(), StoreError>)>;

/// What the thread is asked.
enum Job {
    /// To run a function on the database.
    Run(Box<dyn FnOnce(&mut SqliteStore) -> Answer + Send>),
    /// To hand the rights to these followers, now and after each change, and to
    /// cut the uploads they no longer allow.
    Follow(
        (Vec<Box<dyn RightsFollower>>, UploadCuts),
        oneshot::Sender<Result<(), StoreError>>,
    ),
    /// To close the database, then to say so.
    Close(oneshot::Sender<()>),
}

/// Asynchronous access to the database, cloneable between tasks.
#[derive(Clone)]
pub(crate) struct Database {
    jobs: mpsc::Sender<Job>,
    /// Number of functions asked so far: a test that holds the thread learns
    /// that a request reached it.
    #[cfg(test)]
    asked: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Database {
    /// Opens (and migrates) the database, then starts its thread; `now` dates
    /// the copy made before a migration. The thread stops
    /// at [`close`](Self::close), or when the last copy of `Database`
    /// disappears.
    pub(crate) fn open(path: &Path, now: Timestamp) -> Result<Self, StoreError> {
        Self::spawn(SqliteStore::open(path, now)?)
    }

    /// In-memory database on its thread, for tests.
    #[cfg(test)]
    pub(crate) fn in_memory() -> Result<Self, StoreError> {
        Self::spawn(SqliteStore::open_in_memory()?)
    }

    fn spawn(store: SqliteStore) -> Result<Self, StoreError> {
        let (jobs, receiver) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("disvoice-db".into())
            .spawn(move || serve(store, &receiver))
            .map_err(|_| StoreError::Unavailable)?;
        Ok(Self {
            jobs,
            #[cfg(test)]
            asked: std::sync::Arc::default(),
        })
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

    /// Hands the rights to these followers, in this order: those of now, then
    /// those after each change (`publication`); `cuts` ends the uploads that they
    /// no longer allow. To be called once, before anyone may connect.
    pub(crate) async fn publish_rights_to(
        &self,
        followers: Vec<Box<dyn RightsFollower>>,
        cuts: UploadCuts,
    ) -> Result<(), StoreError> {
        let (started, response) = oneshot::channel();
        let job = Job::Follow((followers, cuts), started);
        self.jobs.send(job).map_err(|_| StoreError::Unavailable)?;
        response.await.map_err(|_| StoreError::Unavailable)?
    }

    /// Number of functions asked so far, run or not.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> u64 {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Runs `job` in the database thread and returns its result, once the
    /// rights it changed, if any, are in the queue of everyone who applies
    /// them. An error may come after the write: its rights could not be read,
    /// and are published later.
    pub(crate) async fn call<R, F>(&self, job: F) -> Result<R, StoreError>
    where
        R: Send + 'static,
        F: FnOnce(&mut SqliteStore) -> R + Send + 'static,
    {
        let (reply, response) = oneshot::channel();
        let job = Job::Run(Box::new(move |store| {
            let result = job(store);
            // The requester may have given up: the response is then lost.
            Box::new(move |published| drop(reply.send(published.map(|()| result))))
        }));
        self.jobs.send(job).map_err(|_| StoreError::Unavailable)?;
        #[cfg(test)]
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        response.await.map_err(|_| StoreError::Unavailable)?
    }
}

/// What the thread does: the jobs in the order they were asked, and the
/// rights published after each one, until it is closed or nobody can ask.
fn serve(mut store: SqliteStore, jobs: &mpsc::Receiver<Job>) {
    let mut publisher = Publisher::default();
    loop {
        let job = match publisher.retry_in() {
            None => jobs.recv().map_err(RecvTimeoutError::from),
            Some(delay) => jobs.recv_timeout(delay),
        };
        match job {
            Ok(Job::Run(job)) => {
                let answer = job(&mut store);
                answer(publisher.after_job(&mut store));
            }
            Ok(Job::Follow(followers, started)) => {
                // The requester may have given up.
                let _ = started.send(publisher.start(&mut store, followers));
            }
            Ok(Job::Close(closed)) => {
                drop(store);
                // The requester may have given up.
                let _ = closed.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => publisher.retry(&mut store),
            Err(RecvTimeoutError::Disconnected) => return,
        }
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
        let database = Database::open(&data.path().join("base.sqlite"), Timestamp(0)).unwrap();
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
