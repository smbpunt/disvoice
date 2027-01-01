//! Profile events of the list of online sessions: pure logic.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{
    MemberCount, Nickname, ProfileEvent, ProfileModeration, ServerMessage, UserId,
};

use super::{OnlineSession, Roster, deliver};
use crate::hub::scope::Person;
use crate::rights::members::sees_member_count;
use crate::rights::{Ownership, Traces};

/// Number of a nickname or a profile picture read or written, increasing in
/// the order of the database: two renames of one user, or a rename during
/// their login, are applied in that order whatever the order they reach the
/// registry in; the same for pictures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ProfileRevision(u64);

/// Dispenser of profile numbers, to be called on the database thread
/// right after the read or the write.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProfileRevisions(Arc<AtomicU64>);

impl ProfileRevisions {
    /// Next number (the first is 1).
    pub(crate) fn next(&self) -> ProfileRevision {
        ProfileRevision(self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

/// A nickname written in the database (F278, F283).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rename {
    /// Renamed user, connected or not.
    pub(crate) user_id: UserId,
    /// New nickname.
    pub(crate) nickname: Nickname,
    /// Renamed by themselves, or by another (an admin).
    pub(crate) by: Ownership,
    /// Number of the write.
    pub(crate) revision: ProfileRevision,
    /// Where they can be read.
    pub(crate) traces: Traces,
}

impl Roster {
    /// New nickname of a user, connected or not: their session takes it,
    /// then every session that knows them receives `nickname_changed` (F602); a target renamed by
    /// another then receives `profile_moderated`, if connected (F283). A
    /// rename older than the last one applied to this user neither applies
    /// nor broadcasts its nickname; its `profile_moderated` still goes.
    pub(crate) fn rename(&mut self, rename: Rename) {
        let Rename {
            user_id,
            nickname,
            by,
            revision,
            traces,
        } = rename;
        let stale = self.renames.get(&user_id);
        if !stale.is_some_and(|(known, _)| *known >= revision) {
            self.renames.insert(user_id, (revision, nickname.clone()));
            if let Some(entry) = self.entries.get_mut(user_id) {
                catch_up(&mut entry.session, revision, &nickname);
            }
            let changed = ProfileEvent::NicknameChanged { user_id, nickname };
            self.tell_acquainted((user_id, &traces), &ServerMessage::Profile(changed));
        }
        // Even late, an admin did touch the nickname of the target.
        match by {
            Ownership::Own => {}
            Ownership::Others => {
                let action = ProfileModeration::NicknameChanged;
                let moderated = ProfileEvent::ProfileModerated { action };
                self.send_to(user_id, ServerMessage::Profile(moderated));
            }
        }
    }

    /// Sends `message`, about the name or the picture of this user, to those who
    /// know them: whoever sees them, reads them where `traces` say, or has them in
    /// a conversation. The same whether they are connected, away or invisible.
    pub(super) fn tell_acquainted(
        &mut self,
        (user, traces): (UserId, &Traces),
        message: &ServerMessage,
    ) {
        let policies = &self.policies;
        let person = Person {
            user,
            seat: self.entries.get(user).and_then(|entry| entry.seat),
        };
        deliver(&mut self.entries, policies, |reader, session| {
            let reader = (reader, session.viewer());
            let known = policies.acquaintance(reader, person, Some(traces));
            known.is_named().then(|| message.clone())
        });
    }

    /// Gives a joining session the nickname of a rename written after its
    /// login read the database.
    pub(crate) fn catch_up_nickname(&self, session: &mut OnlineSession) {
        if let Some((revision, nickname)) = self.renames.get(&session.user.user_id) {
            catch_up(session, *revision, nickname);
        }
    }

    /// Number of members read by the login of `joined`, once joined
    /// (F314). Larger than the last one known, it goes to the other
    /// sessions that see the members; the newcomer read it, or a larger one, in its `welcome`.
    /// The first one only sets the number: no session was there before.
    pub(crate) fn announce_members(&mut self, count: MemberCount, joined: UserId) {
        let known = self.members;
        if known.is_some_and(|known| known >= count) {
            return;
        }
        self.members = Some(count);
        if known.is_some() {
            let changed = ProfileEvent::MemberCountChanged { count };
            let message = ServerMessage::Profile(changed);
            deliver(&mut self.entries, &self.policies, |user, session| {
                (user != joined && sees_member_count(session.powers)).then(|| message.clone())
            });
        }
    }
}

/// The session takes `nickname` if it was written after the one it holds.
fn catch_up(session: &mut OnlineSession, revision: ProfileRevision, nickname: &Nickname) {
    if revision > session.nickname_revision {
        session.user.nickname = nickname.clone();
        session.nickname_revision = revision;
    }
}

#[cfg(test)]
mod tests {
    use crate::rights::fixtures::{Rank, standing_of};
    use disvoice_protocol::{OnlineUser, Status};
    use tokio::sync::mpsc;

    use super::*;
    use crate::config::MaxUsers;
    use crate::hub::OnlineSession;
    use crate::rights::Powers;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn session(id: u64) -> OnlineSession {
        let user = OnlineUser {
            user_id: user(id),
            nickname: Nickname::new(format!("user{id}")).unwrap(),
            standing: standing_of(Rank::Member),
            status: Status::Online,
            avatar: None,
        };
        OnlineSession {
            powers: Powers::member(),
            ..OnlineSession::new(user)
        }
    }

    /// A roster with sessions 1 and 2, and their queues.
    fn roster() -> (Roster, [mpsc::Receiver<ServerMessage>; 2]) {
        let mut roster = Roster::default();
        let limit = MaxUsers::new(10).unwrap();
        let mut join = |id| {
            let (outbox, inbox) = mpsc::channel(8);
            roster.join(session(id), outbox, limit).unwrap();
            inbox
        };
        let queues = [join(1), join(2)];
        (roster, queues)
    }

    fn received(queue: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
        std::iter::from_fn(|| queue.try_recv().ok()).collect()
    }

    fn rename(id: u64, nickname: &str, by: Ownership, revision: u64) -> Rename {
        Rename {
            user_id: user(id),
            nickname: Nickname::new(nickname).unwrap(),
            by,
            revision: ProfileRevision(revision),
            traces: Traces::default(),
        }
    }

    fn changed(id: u64, nickname: &str) -> ServerMessage {
        let nickname = Nickname::new(nickname).unwrap();
        let event = ProfileEvent::NicknameChanged {
            user_id: user(id),
            nickname,
        };
        ServerMessage::Profile(event)
    }

    #[test]
    fn a_rename_reaches_everyone_and_the_list() {
        let (mut roster, [mut first, mut second]) = roster();
        roster.rename(rename(1, "alicia", Ownership::Own, 1));
        assert_eq!(received(&mut first), [changed(1, "alicia")]);
        assert_eq!(received(&mut second), [changed(1, "alicia")]);
        let users = roster.users_for(user(1));
        assert_eq!(users[0].nickname.as_str(), "alicia");
    }

    #[test]
    fn a_target_renamed_by_an_admin_is_told_after_the_rename() {
        let (mut roster, [mut first, mut second]) = roster();
        roster.rename(rename(2, "robert", Ownership::Others, 1));
        assert_eq!(received(&mut first), [changed(2, "robert")]);
        let action = ProfileModeration::NicknameChanged;
        let moderated = ServerMessage::Profile(ProfileEvent::ProfileModerated { action });
        assert_eq!(received(&mut second), [changed(2, "robert"), moderated]);
    }

    #[test]
    fn an_offline_user_is_renamed_for_the_others() {
        let (mut roster, [mut first, _second]) = roster();
        roster.rename(rename(9, "zoé", Ownership::Others, 1));
        assert_eq!(received(&mut first), [changed(9, "zoé")]);
    }

    /// Two renames of one user reach the registry in the reverse order of
    /// the database: the older nickname is dropped, but the target still
    /// learns that an admin touched it.
    #[test]
    fn a_late_rename_is_dropped() {
        let (mut roster, [mut first, _second]) = roster();
        roster.rename(rename(1, "carole", Ownership::Own, 2));
        roster.rename(rename(1, "alicia", Ownership::Others, 1));
        let action = ProfileModeration::NicknameChanged;
        let moderated = ServerMessage::Profile(ProfileEvent::ProfileModerated { action });
        assert_eq!(received(&mut first), [changed(1, "carole"), moderated]);
        assert_eq!(roster.users_for(user(1))[0].nickname.as_str(), "carole");
    }

    /// A rename written after the login of a session read its nickname is
    /// applied when the session joins; an older one is not.
    #[test]
    fn a_joining_session_catches_up_with_a_later_rename() {
        let (mut roster, _queues) = roster();
        roster.rename(rename(3, "carole", Ownership::Others, 5));
        let mut late = session(3);
        late.nickname_revision = ProfileRevision(4);
        roster.catch_up_nickname(&mut late);
        assert_eq!(late.user.nickname.as_str(), "carole");
        let mut fresh = session(3);
        fresh.nickname_revision = ProfileRevision(6);
        roster.catch_up_nickname(&mut fresh);
        assert_eq!(fresh.user.nickname.as_str(), "user3");
    }

    #[test]
    fn the_number_of_members_only_grows() {
        let (mut roster, [mut first, mut second]) = roster();
        let count = |value| MemberCount::new(value).unwrap();
        let message = |value| {
            ServerMessage::Profile(ProfileEvent::MemberCountChanged {
                count: count(value),
            })
        };
        roster.announce_members(count(3), user(1));
        roster.announce_members(count(3), user(2));
        roster.announce_members(count(5), user(2));
        roster.announce_members(count(4), user(1));
        roster.announce_members(count(6), user(1));
        assert_eq!(received(&mut first), [message(5)]);
        assert_eq!(received(&mut second), [message(6)]);
    }
}
