//! Saving of the pinned fingerprints, one write after the other, in a task
//! of its own: the manager hands over a copy and goes on at once, so that
//! applying an event never waits for the disk. Reading the events
//! ([`super::ServerManager::next_event`]) stays cancel safe: an engine woken
//! by something else while a first connection is pinned loses nothing.

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::address::ServerAddress;
use crate::known_servers::KnownServers;

/// A copy to write, with the server whose fingerprint it adds.
type Copy = (KnownServers, ServerAddress);

/// Writer of the known servers file, started at the first save.
#[derive(Default)]
pub(super) struct KnownWriter {
    queue: Option<mpsc::UnboundedSender<Copy>>,
    task: Option<JoinHandle<()>>,
}

impl KnownWriter {
    /// Saves this copy, which adds the fingerprint of `address`, after the
    /// ones handed over before.
    pub(super) fn save(&mut self, known: KnownServers, address: ServerAddress) {
        let queue = self.queue.get_or_insert_with(|| {
            let (queue, copies) = mpsc::unbounded_channel();
            self.task = Some(tokio::spawn(write_all(copies)));
            queue
        });
        // The task only ends when the queue is dropped.
        let _ = queue.send((known, address));
    }

    /// Waits for the copies handed over to be written; a later save starts
    /// the writer again.
    pub(super) async fn flush(&mut self) {
        self.queue = None;
        if let Some(task) = self.task.take()
            && let Err(error) = task.await
        {
            tracing::warn!("known servers writer stopped: {error}");
        }
    }
}

/// Writes each copy, the latest only when several wait, outside the async
/// tasks.
async fn write_all(mut copies: mpsc::UnboundedReceiver<Copy>) {
    while let Some(mut copy) = copies.recv().await {
        while let Ok(newer) = copies.try_recv() {
            copy = newer;
        }
        let (known, address) = copy;
        match tokio::task::spawn_blocking(move || known.save()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("fingerprint of {address} not saved: {error}"),
            Err(error) => tracing::warn!("fingerprint of {address} not saved: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::ServerAddress;
    use crate::fingerprint::Fingerprint;

    /// Copies handed over one after the other end up written, the last one
    /// winning, once the writer is closed.
    #[tokio::test]
    async fn the_last_copy_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut known = KnownServers::load(dir.path()).unwrap();
        let mut writer = KnownWriter::default();
        let one = ServerAddress::new("un.example.org", 7000).unwrap();
        let two = ServerAddress::new("deux.example.org", 7000).unwrap();
        known.trust(&one, Fingerprint::of_certificate(b"un"));
        writer.save(known.clone(), one.clone());
        known.trust(&two, Fingerprint::of_certificate(b"deux"));
        writer.save(known.clone(), two.clone());
        writer.flush().await;
        let read = KnownServers::load(dir.path()).unwrap();
        assert_eq!(read.pinned(&one), Some(Fingerprint::of_certificate(b"un")));
        assert_eq!(
            read.pinned(&two),
            Some(Fingerprint::of_certificate(b"deux"))
        );
    }
}
