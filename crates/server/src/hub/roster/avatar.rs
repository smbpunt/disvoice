//! Profile pictures in the list of online sessions (F298, F302): pure
//! logic. A change is not a presence: it goes to every session that knows the
//! member (F602), whether they are connected, offline or invisible (S12).

use disvoice_protocol::{AvatarId, ProfileEvent, ProfileModeration, ServerMessage, UserId};

use super::profile::ProfileRevision;
use super::{OnlineSession, Roster};
use crate::rights::{Ownership, Traces};

/// What happened to a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AvatarUpdate {
    /// The member gave themselves this new picture (F298).
    Set(AvatarId),
    /// The picture was removed, by the member themselves or by another (an
    /// admin, F302).
    Removed(Ownership),
}

impl AvatarUpdate {
    /// Picture after the change.
    fn avatar(&self) -> Option<AvatarId> {
        match self {
            AvatarUpdate::Set(avatar) => Some(avatar.clone()),
            AvatarUpdate::Removed(_) => None,
        }
    }
}

/// A picture written in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AvatarChange {
    /// Member, connected or not.
    pub(crate) user_id: UserId,
    /// What happened.
    pub(crate) update: AvatarUpdate,
    /// Number of the write.
    pub(crate) revision: ProfileRevision,
    /// Where they can be read.
    pub(crate) traces: Traces,
}

impl Roster {
    /// New picture of a user, connected or not: their session takes it,
    /// then every session that knows them receives `avatar_changed`
    /// (F602); a target whose picture
    /// another removed then receives `profile_moderated`, if connected
    /// (F302). A change older than the last one applied to this user
    /// neither applies nor broadcasts; its `profile_moderated` still goes.
    pub(crate) fn change_avatar(&mut self, change: AvatarChange) {
        let AvatarChange {
            user_id,
            update,
            revision,
            traces,
        } = change;
        let avatar = update.avatar();
        let stale = self.avatars.get(&user_id);
        if !stale.is_some_and(|(known, _)| *known >= revision) {
            self.avatars.insert(user_id, (revision, avatar.clone()));
            if let Some(entry) = self.entries.get_mut(user_id) {
                catch_up(&mut entry.session, revision, &avatar);
            }
            let changed = ProfileEvent::AvatarChanged { user_id, avatar };
            self.tell_acquainted((user_id, &traces), &ServerMessage::Profile(changed));
        }
        match update {
            AvatarUpdate::Set(_) | AvatarUpdate::Removed(Ownership::Own) => {}
            AvatarUpdate::Removed(Ownership::Others) => {
                let action = ProfileModeration::AvatarRemoved;
                let moderated = ProfileEvent::ProfileModerated { action };
                self.send_to(user_id, ServerMessage::Profile(moderated));
            }
        }
    }

    /// Gives a joining session the picture of a change written after its
    /// login read the database.
    pub(crate) fn catch_up_avatar(&self, session: &mut OnlineSession) {
        if let Some((revision, avatar)) = self.avatars.get(&session.user.user_id) {
            catch_up(session, *revision, avatar);
        }
    }
}

/// The session takes `avatar` if it was written after the one it holds.
fn catch_up(session: &mut OnlineSession, revision: ProfileRevision, avatar: &Option<AvatarId>) {
    if revision > session.avatar_revision {
        session.user.avatar = avatar.clone();
        session.avatar_revision = revision;
    }
}

#[cfg(test)]
mod tests {
    use crate::rights::fixtures::{Rank, standing_of};
    use disvoice_protocol::{Nickname, OnlineUser, Status};
    use tokio::sync::mpsc;

    use super::*;
    use crate::config::MaxUsers;
    use crate::rights::Powers;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn picture(text: &str) -> AvatarId {
        AvatarId::new(text).unwrap()
    }

    fn revision(number: u64) -> ProfileRevision {
        let revisions = super::super::ProfileRevisions::default();
        (1..number).for_each(|_| {
            revisions.next();
        });
        revisions.next()
    }

    fn session(id: u64, status: Status) -> OnlineSession {
        let user = OnlineUser {
            user_id: user(id),
            nickname: Nickname::new(format!("user{id}")).unwrap(),
            standing: standing_of(Rank::Member),
            status,
            avatar: None,
        };
        OnlineSession {
            powers: Powers::member(),
            ..OnlineSession::new(user)
        }
    }

    /// A roster with sessions 1 (invisible) and 2, and their queues.
    fn roster() -> (Roster, [mpsc::Receiver<ServerMessage>; 2]) {
        let mut roster = Roster::default();
        let limit = MaxUsers::new(10).unwrap();
        let mut join = |id, status| {
            let (outbox, inbox) = mpsc::channel(8);
            roster.join(session(id, status), outbox, limit).unwrap();
            inbox
        };
        let queues = [join(1, Status::Invisible), join(2, Status::Online)];
        (roster, queues)
    }

    fn received(queue: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
        std::iter::from_fn(|| queue.try_recv().ok()).collect()
    }

    fn change(id: u64, update: AvatarUpdate, number: u64) -> AvatarChange {
        AvatarChange {
            user_id: user(id),
            update,
            revision: revision(number),
            traces: Traces::default(),
        }
    }

    fn changed(id: u64, avatar: Option<&str>) -> ServerMessage {
        ServerMessage::Profile(ProfileEvent::AvatarChanged {
            user_id: user(id),
            avatar: avatar.map(picture),
        })
    }

    fn removed_by_an_admin() -> ServerMessage {
        let action = ProfileModeration::AvatarRemoved;
        ServerMessage::Profile(ProfileEvent::ProfileModerated { action })
    }

    /// An invisible member changes their picture: everyone hears it, as for
    /// an offline one, and the list of the member themselves follows.
    #[test]
    fn a_new_picture_reaches_everyone_whoever_its_owner() {
        let (mut roster, [mut first, mut second]) = roster();
        roster.change_avatar(change(1, AvatarUpdate::Set(picture("p1")), 1));
        assert_eq!(received(&mut first), [changed(1, Some("p1"))]);
        assert_eq!(received(&mut second), [changed(1, Some("p1"))]);
        let own = roster.users_for(user(1));
        let me = own.iter().find(|seen| seen.user_id == user(1)).unwrap();
        assert_eq!(me.avatar, Some(picture("p1")));
        roster.change_avatar(change(9, AvatarUpdate::Removed(Ownership::Others), 2));
        assert_eq!(received(&mut second), [changed(9, None)]);
    }

    #[test]
    fn a_target_whose_picture_an_admin_removed_is_told_after() {
        let (mut roster, [mut first, mut second]) = roster();
        roster.change_avatar(change(2, AvatarUpdate::Removed(Ownership::Others), 1));
        assert_eq!(received(&mut first), [changed(2, None)]);
        assert_eq!(
            received(&mut second),
            [changed(2, None), removed_by_an_admin()]
        );
        roster.change_avatar(change(2, AvatarUpdate::Removed(Ownership::Own), 2));
        assert_eq!(received(&mut second), [changed(2, None)]);
    }

    /// Two changes reach the registry in the reverse order of the
    /// database: the older is dropped, its `profile_moderated` still goes.
    #[test]
    fn a_late_change_is_dropped() {
        let (mut roster, [_first, mut second]) = roster();
        roster.change_avatar(change(2, AvatarUpdate::Set(picture("new")), 3));
        roster.change_avatar(change(2, AvatarUpdate::Removed(Ownership::Others), 2));
        assert_eq!(
            received(&mut second),
            [changed(2, Some("new")), removed_by_an_admin()]
        );
        let seen = roster.users_for(user(2));
        assert_eq!(seen.len(), 1, "the invisible member stays hidden");
        assert_eq!(seen[0].avatar, Some(picture("new")));
    }

    /// A picture written after the login of a session read the database is
    /// applied when the session joins; an older one is not.
    #[test]
    fn a_joining_session_catches_up_with_a_later_picture() {
        let (mut roster, _queues) = roster();
        roster.change_avatar(change(3, AvatarUpdate::Set(picture("p3")), 5));
        let mut late = session(3, Status::Online);
        late.avatar_revision = revision(4);
        roster.catch_up_avatar(&mut late);
        assert_eq!(late.user.avatar, Some(picture("p3")));
        let mut fresh = session(3, Status::Online);
        fresh.avatar_revision = revision(6);
        roster.catch_up_avatar(&mut fresh);
        assert_eq!(fresh.user.avatar, None);
    }
}
