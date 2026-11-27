//! Thread dédié à SQLite : les tâches Tokio lui envoient des fonctions à
//! exécuter et attendent la réponse sans jamais bloquer.

use std::path::Path;
use std::sync::mpsc;

use tokio::sync::oneshot;

use super::{SqliteStore, StoreError};

type Job = Box<dyn FnOnce(&mut SqliteStore) + Send>;

/// Accès asynchrone à la base, clonable entre les tâches.
#[derive(Clone)]
pub(crate) struct Database {
    jobs: mpsc::Sender<Job>,
}

impl Database {
    /// Ouvre (et migre) la base, puis démarre son thread. Le thread s'arrête
    /// quand la dernière copie de `Database` disparaît.
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        Self::spawn(SqliteStore::open(path)?)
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

    /// Exécute `job` dans le thread de la base et rend son résultat.
    pub(crate) async fn call<R, F>(&self, job: F) -> Result<R, StoreError>
    where
        R: Send + 'static,
        F: FnOnce(&mut SqliteStore) -> R + Send + 'static,
    {
        let (reply, response) = oneshot::channel();
        let job: Job = Box::new(move |store| {
            // Le demandeur a pu abandonner : la réponse est alors perdue.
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
