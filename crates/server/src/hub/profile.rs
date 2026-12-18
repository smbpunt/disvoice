//! Profile events that go through the registry, so that its list of online
//! users stays in step with what is broadcast: nickname (F278, F283) and
//! number of members (F314).

use disvoice_protocol::{MemberCount, UserId};

use super::roster::{NicknameRevisions, Rename, Roster};
use super::{Command, HubClosed, HubHandle};

/// Profile command of the registry.
pub(super) enum ProfileCommand {
    Rename(Rename),
    Members { count: MemberCount, joined: UserId },
}

pub(super) fn handle(roster: &mut Roster, command: ProfileCommand) {
    match command {
        ProfileCommand::Rename(rename) => roster.rename(rename),
        ProfileCommand::Members { count, joined } => roster.announce_members(count, joined),
    }
}

impl HubHandle {
    /// Dispenser of nickname numbers, to be called on the database thread
    /// right after a nickname is read or written.
    pub(crate) fn nickname_revisions(&self) -> NicknameRevisions {
        self.nicknames.clone()
    }

    /// New nickname of a user, connected or not, already written: their
    /// session takes it, every session receives `nickname_changed`, and a
    /// target renamed by another (an admin) then receives
    /// `profile_moderated` (F283). A rename older than one already applied
    /// to this user is dropped.
    pub(crate) async fn rename(&self, rename: Rename) -> Result<(), HubClosed> {
        self.send(Command::Profile(ProfileCommand::Rename(rename)))
            .await
    }

    /// Number of members read by the login of `joined`, once its session
    /// joined (F314): broadcast to the other sessions if it is larger than
    /// the last one known. A refused connection announces nothing; the
    /// identity it created is counted at the next successful connection.
    pub(crate) async fn announce_members(
        &self,
        count: MemberCount,
        joined: UserId,
    ) -> Result<(), HubClosed> {
        let command = ProfileCommand::Members { count, joined };
        self.send(Command::Profile(command)).await
    }
}
