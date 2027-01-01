//! What an event changes in the rows at hand: a nickname, a picture, roles.

use disvoice_protocol::{AvatarId, Nickname, Standing, UserId};

use super::MemberLists;
use super::reading::Lists;

impl MemberLists {
    /// A member is renamed: their rows follow where they are.
    pub(crate) fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        self.each_of(user, |name, _| name.clone_from(nickname));
        self.corrected();
    }

    /// A member has another picture, or none.
    pub(crate) fn pictured(&mut self, user: UserId, picture: Option<&AvatarId>) {
        self.each_of(user, |_, avatar| *avatar = picture.cloned());
        self.corrected();
    }

    /// A member has other roles, or is protected otherwise; `visitor` says of
    /// someone whether they were given no role.
    pub(crate) fn ranked(
        &mut self,
        user: UserId,
        standing: &Standing,
        visitor: impl Fn(&Standing) -> bool,
    ) {
        for lists in self.lists_at_hand() {
            lists.ranked(user, standing, &visitor);
        }
        // The rows at hand may be others now.
        self.revision += 1;
        self.corrected();
    }

    /// Those shown, and those of a reading under way.
    fn lists_at_hand(&mut self) -> impl Iterator<Item = &mut Lists> {
        let reading = self.reading.as_mut().map(|reading| &mut reading.lists);
        self.shown.as_mut().into_iter().chain(reading)
    }

    /// A page on its way may have been read before the change.
    fn corrected(&mut self) {
        if self.sent.is_some() {
            self.moved();
        }
    }

    /// Changes the rows of `user`, those of a reading under way too.
    fn each_of(&mut self, user: UserId, change: impl Fn(&mut Nickname, &mut Option<AvatarId>)) {
        for lists in self.lists_at_hand() {
            let offline = lists.offline.rows_mut().iter_mut();
            let members = offline.chain(lists.visitors.rows_mut());
            for row in members.filter(|row| row.user_id == user) {
                change(&mut row.nickname, &mut row.avatar);
            }
            let bans = lists.bans.rows_mut().iter_mut();
            let banned = bans.filter_map(|ban| ban.member.as_mut());
            for row in banned.filter(|row| row.user_id == user) {
                change(&mut row.nickname, &mut row.avatar);
            }
        }
    }
}
