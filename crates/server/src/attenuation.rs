//! Attenuation of the priority speaker (F437, F438): the request of an
//! admin, and its announcement after any change, by a request or by a
//! configuration.
//!
//! The writes are ordered by the database thread, the announcements by
//! [`Announcements`]: each one reads the value again once its turn has come,
//! so the last one heard is always the last one written. `view_refreshed`,
//! which carries the value too, waits for the same turn (`view::refresh`).

use disvoice_protocol::{ErrorCode, PriorityAttenuation, PriorityEvent, ServerMessage};
use tokio::sync::Mutex;

use crate::administration::LimitsWriter;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;
use crate::voice::requests::current_role;

/// Turn of the messages that carry the attenuation to connected sessions,
/// held from the reading of the value to its hand-over to the registry.
#[derive(Debug, Default)]
pub(crate) struct Announcements(Mutex<()>);

impl Announcements {
    /// Reads a value with `read` and hands it over with `send`, alone.
    pub(crate) async fn in_turn<T>(
        &self,
        read: impl Future<Output = Result<T, ErrorCode>>,
        send: impl AsyncFnOnce(T) -> Result<(), ErrorCode>,
    ) -> Result<(), ErrorCode> {
        let _turn = self.0.lock().await;
        send(read.await?).await
    }
}

/// `set_priority_attenuation`: stores, then tells everyone. The value
/// already set changes nothing and tells nobody.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    percent: PriorityAttenuation,
) -> Result<(), ErrorCode> {
    // Role from the registry: a very recent demotion already counts.
    let role = current_role(context, caller).await?;
    authorize(role, Action::ManageServer)?;
    let changed = context
        .database
        .call(move |store| {
            if store.server_settings()?.priority_attenuation == percent {
                return Ok::<_, StoreError>(false);
            }
            store.set_priority_attenuation(percent)?;
            Ok(true)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
    if changed {
        publish(context, percent).await?;
    }
    Ok(())
}

/// `priority_attenuation_changed` to everyone after `written` was stored,
/// with the value stored now: the listeners lower the others themselves. If
/// it cannot be read again, `written` is told rather than nothing.
pub(crate) async fn publish(
    context: &Context,
    written: PriorityAttenuation,
) -> Result<(), ErrorCode> {
    let read = async { Ok(current(context).await.unwrap_or(written)) };
    let send = async |percent| {
        let changed = PriorityEvent::PriorityAttenuationChanged { percent };
        let message = ServerMessage::Priority(changed);
        let sent = context.hub.broadcast(Scope::Everyone, message);
        sent.await.map_err(internal)
    };
    context.attenuation.in_turn(read, send).await
}

/// Attenuation stored now.
async fn current(context: &Context) -> Result<PriorityAttenuation, ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(settings.priority_attenuation)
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
