//! Turn of the announcements of a setting that two changes in a row may tell
//! at the same time: attenuation of the priority speaker (F438), limits of
//! the videos (F474), maximum size of a file, settings of the link previews,
//! theme of the server (F506), switches of the server
//! (`server_features_changed`), status of the music and videos (F546). A
//! launch and the nickname shown by an entry take their turn too: each reads
//! what it depends on again.
//!
//! The writes are ordered by the database thread, the announcements by
//! [`Announcements`]: each one reads the value again once its turn has come,
//! so the last one heard is always the last one written. The states sent by
//! `welcome` and `view_refreshed`, which carry these values too, are read in
//! the same turn (`net::handshake`, `view::refresh`).

use disvoice_protocol::ErrorCode;
use tokio::sync::Mutex;

/// Turn of the messages that carry one of these settings to connected
/// sessions, held from the reading of the value to its hand-over to the
/// registry.
#[derive(Debug, Default)]
pub(crate) struct Announcements(Mutex<()>);

impl Announcements {
    /// Reads a value with `read` and hands it over with `send`, alone.
    pub(crate) async fn in_turn<T, R>(
        &self,
        read: impl Future<Output = Result<T, ErrorCode>>,
        send: impl AsyncFnOnce(T) -> Result<R, ErrorCode>,
    ) -> Result<R, ErrorCode> {
        let _turn = self.0.lock().await;
        send(read.await?).await
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use tokio::sync::Notify;

    use super::*;

    /// A first announcement has read 40 and is slow to go out; 60 is written
    /// and announced meanwhile: 60 is still the last one heard.
    #[tokio::test]
    async fn the_last_value_written_is_the_last_one_told() {
        let (stored, told) = (Cell::new(40), RefCell::new(Vec::new()));
        let (reading, release) = (Notify::new(), Notify::new());
        let announcements = Announcements::default();
        let slow = announcements.in_turn(async { Ok(stored.get()) }, async |value| {
            reading.notify_one();
            release.notified().await;
            told.borrow_mut().push(value);
            Ok(())
        });
        let next = async {
            reading.notified().await;
            stored.set(60);
            let second = announcements.in_turn(async { Ok(stored.get()) }, async |value| {
                told.borrow_mut().push(value);
                Ok(())
            });
            let unblock = async {
                // The second one had every chance to go first.
                tokio::task::yield_now().await;
                release.notify_one();
            };
            tokio::join!(second, unblock).0
        };
        let (slow, next) = tokio::join!(slow, next);
        assert_eq!((slow, next), (Ok(()), Ok(())));
        assert_eq!(told.into_inner(), [40, 60]);
    }
}
