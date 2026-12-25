//! The screen kept on while the model says that a watched share is in sight
//! (F489): one request at most, given back as soon as none is, and at the
//! latest when the engine stops. Thin layer around a [`ScreenAwake`].

use std::sync::Arc;

use tokio::task::JoinHandle;

use crate::desktop::ScreenAwake;

/// The request to the system, if one is held.
pub(super) struct AwakeDriver {
    system: Option<Arc<dyn ScreenAwake>>,
    /// Asked for, once: a system that refuses is not asked again for the same
    /// share in sight.
    held: bool,
    /// Last call to the system, which follows those before it.
    last: Option<JoinHandle<()>>,
}

impl AwakeDriver {
    /// Without a system, nothing is ever asked.
    pub(super) fn new(system: Option<Arc<dyn ScreenAwake>>) -> Self {
        Self {
            system,
            held: false,
            last: None,
        }
    }

    /// Asks the system, or gives the request back, only when that changes;
    /// outside the engine task, in the order of the calls.
    pub(super) fn follow(&mut self, wanted: bool) {
        let Some(system) = self.system.as_ref().filter(|_| wanted != self.held) else {
            return;
        };
        self.held = wanted;
        let system = Arc::clone(system);
        let before = self.last.take();
        self.last = Some(tokio::spawn(async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            let call = move || {
                if wanted {
                    system.hold();
                } else {
                    system.release();
                }
            };
            if let Err(error) = tokio::task::spawn_blocking(call).await {
                tracing::warn!("screen sleep not changed: {error}");
            }
        }));
    }

    /// Gives the request back, and waits until the system has it.
    pub(super) async fn close(&mut self) {
        self.follow(false);
        if let Some(last) = self.last.take() {
            let _ = last.await;
        }
    }
}
