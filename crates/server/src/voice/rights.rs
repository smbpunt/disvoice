//! How the voice task gets the rights: from the database thread, in its queue
//! of commands, before any command that follows the change.

use std::sync::Arc;

use tokio::sync::mpsc;

use super::VoiceHandle;
use super::handle::Command;
use crate::rights::RightsTable;
use crate::storage::RightsFollower;

/// Weak access to the voice task: the database thread must not keep it alive.
struct Follower(mpsc::WeakSender<Command>);

impl RightsFollower for Follower {
    fn follow(&self, table: Arc<RightsTable>) {
        // Stopped: so is the server.
        if let Some(commands) = self.0.upgrade() {
            let _ = commands.blocking_send(Command::Rights(table));
        }
    }
}

impl VoiceHandle {
    /// What hands the voice task the new rights, for the database thread.
    pub(crate) fn rights_follower(&self) -> Box<dyn RightsFollower> {
        Box::new(Follower(self.commands.downgrade()))
    }

    /// Hands over a table as the database thread does.
    #[cfg(test)]
    pub(super) async fn follow(&self, table: Arc<RightsTable>) {
        let handed = self.commands.send(Command::Rights(table)).await;
        assert!(handed.is_ok(), "the voice task runs");
    }
}
