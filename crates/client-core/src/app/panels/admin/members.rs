//! "Members" tab of the admin menu (F41, F584, F616): its search, its filter,
//! its lists, who is in which group, the ban being prepared and the pure rules of its
//! duration.

use std::collections::HashSet;

use disvoice_protocol::{
    Ban, BanDuration, BanSeconds, MemberQuery, OfflineMember, OnlineUser, RoleId, UserId,
};
use disvoice_text::matches_nickname;

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::focus::{BanEntry, Form};
use super::super::super::intent::{
    AdminIntent, AdminMemberIntent, BanChoice, Intent, MemberList, SelectId, ShownMembers,
};
use super::super::super::member_lists::{Lists, MemberLists};
use crate::i18n::{AdminLabel, Translated};
use crate::state::ServerState;
use crate::state::rights::MemberGesture;

/// Ban being prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BanDraft {
    pub(crate) user: UserId,
    pub(crate) choice: BanChoice,
    pub(crate) custom: FieldText,
    pub(crate) error: Option<Translated>,
}

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MembersPanel {
    pub(crate) search: FieldText,
    /// Everyone, or the visitors alone.
    pub(crate) filter: ShownMembers,
    pub(crate) lists: MemberLists,
    pub(crate) ban: Option<BanDraft>,
}

/// What a group shows, and its number: that of the whole list, less those
/// at hand who are now in another group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group<'a, R> {
    pub(crate) rows: Vec<&'a R>,
    /// `None`: not known yet for this search.
    pub(crate) total: Option<u64>,
}

impl MembersPanel {
    pub(super) fn new(revisions: &mut Revisions) -> Self {
        Self {
            search: FieldText::written("", revisions),
            filter: ShownMembers::Everyone,
            lists: MemberLists::default(),
            ban: None,
        }
    }

    /// Prepares the ban of a user.
    pub(super) fn start_ban(&mut self, user: UserId, revisions: &mut Revisions) {
        self.ban = Some(BanDraft {
            user,
            choice: BanChoice::Day,
            custom: FieldText::written("", revisions),
            error: None,
        });
    }

    /// Form of the tab, for the keyboard (F71).
    pub(super) fn form(&self) -> Form {
        Form::AdminMembers(match &self.ban {
            Some(ban) if ban.choice == BanChoice::Custom => BanEntry::Shown,
            Some(_) | None => BanEntry::Hidden,
        })
    }

    /// What is searched for; blank, everyone.
    pub(crate) fn query(&self) -> Option<MemberQuery> {
        MemberQuery::new(self.search.text()).ok()
    }

    /// Those shown that I see connected, me included, in the order of their
    /// column.
    pub(crate) fn online<'a>(&self, state: &'a ServerState) -> Vec<&'a OnlineUser> {
        self.online_in(self.filter, state)
    }

    fn online_in<'a>(&self, filter: ShownMembers, state: &'a ServerState) -> Vec<&'a OnlineUser> {
        let query = self.query();
        let mut online = state.column();
        online.retain(|user| {
            let kept = match filter {
                ShownMembers::Everyone => true,
                ShownMembers::Visitors => state.roles().is_visitor(&user.standing),
            };
            kept && found(query.as_ref(), user.nickname.as_str())
        });
        online
    }

    /// The list of those shown that I do not see connected.
    pub(crate) fn offline_list(&self) -> MemberList {
        match self.filter {
            ShownMembers::Everyone => MemberList::Offline,
            ShownMembers::Visitors => MemberList::Visitors,
        }
    }

    /// Those shown that I do not see connected. Who arrives or is banned leaves
    /// at once, before the pages are read again. Nothing here says who is
    /// invisible: their row is the one of anybody gone (F586).
    pub(crate) fn offline(&self, state: &ServerState) -> Group<'_, OfflineMember> {
        self.offline_in(self.filter, state)
    }

    /// How many answer the search under this filter, connected or not; `None`:
    /// not known yet.
    pub(crate) fn count(&self, filter: ShownMembers, state: &ServerState) -> Option<u64> {
        let offline = self.offline_in(filter, state).total?;
        Some(offline + self.online_in(filter, state).len() as u64)
    }

    fn offline_in(&self, filter: ShownMembers, state: &ServerState) -> Group<'_, OfflineMember> {
        let Some(lists) = self.lists.shown() else {
            return Group::unknown();
        };
        let pages = match filter {
            ShownMembers::Everyone => &lists.offline,
            ShownMembers::Visitors => &lists.visitors,
        };
        let banned = lists.bans.rows().iter();
        let banned: HashSet<UserId> = banned.filter_map(member_of).collect();
        let elsewhere = |member: &OfflineMember| {
            is_online(state, member.user_id) || banned.contains(&member.user_id)
        };
        self.group(lists, pages.rows(), pages.total(), |row| {
            (
                elsewhere(row),
                found(self.query().as_ref(), row.nickname.as_str()),
            )
        })
    }

    /// The banned.
    pub(crate) fn banned(&self, state: &ServerState) -> Group<'_, Ban> {
        let Some(lists) = self.lists.shown() else {
            return Group::unknown();
        };
        self.group(lists, lists.bans.rows(), lists.bans.total(), |ban| {
            let elsewhere = member_of(ban).is_some_and(|user| is_online(state, user));
            (elsewhere, ban_found(self.query().as_ref(), ban))
        })
    }

    /// `judged` says of a row whether it is now in another group, and whether
    /// it answers the search typed: the rows of the former one are kept
    /// until its answer, without a number.
    fn group<'a, R>(
        &self,
        lists: &Lists,
        rows: &'a [R],
        total: u64,
        judged: impl Fn(&R) -> (bool, bool),
    ) -> Group<'a, R> {
        let current = lists.query == self.query();
        let mut gone = 0;
        let rows = rows.iter().filter(|row| {
            let (elsewhere, answers) = judged(row);
            gone += u64::from(elsewhere);
            !elsewhere && (current || answers)
        });
        let rows = rows.collect();
        Group {
            rows,
            total: current.then(|| total.saturating_sub(gone)),
        }
    }

    /// The nickname of a member with a row, connected or not, but for mine.
    pub(crate) fn nickname_of(&self, user: UserId, state: &ServerState) -> Option<String> {
        self.nickname_in(self.filter, user, state)
    }

    fn nickname_in(
        &self,
        filter: ShownMembers,
        user: UserId,
        state: &ServerState,
    ) -> Option<String> {
        if user == state.user_id() {
            return None;
        }
        let online = self.online_in(filter, state).into_iter();
        let online = online.filter(|known| known.user_id == user);
        let mut online = online.map(|known| known.nickname.to_string());
        online.next().or_else(|| {
            let offline = self.offline_in(filter, state).rows.into_iter();
            let mut offline = offline.filter(|known| known.user_id == user);
            offline.next().map(|known| known.nickname.to_string())
        })
    }

    /// May I do this to this member? What their row says of them counts for
    /// whoever is not connected.
    pub(crate) fn allows(&self, user: UserId, gesture: MemberGesture, state: &ServerState) -> bool {
        let lists = self.lists.shown();
        let mut rows = lists.iter().flat_map(|lists| {
            let offline = lists.offline.rows().iter();
            offline.chain(lists.visitors.rows())
        });
        let told = rows.find(|row| row.user_id == user);
        state.may_on_known(user, told.map(|row| &row.standing), gesture)
    }

    /// Has this member no row any more, under no filter, once nothing is
    /// awaited? Between a departure and the pages that say it, nobody is gone.
    pub(crate) fn is_gone(&self, user: UserId, state: &ServerState) -> bool {
        let everyone = ShownMembers::Everyone;
        self.lists.settled() && self.nickname_in(everyone, user, state).is_none()
    }

    /// Has this member no row under the filter chosen, once nothing is awaited:
    /// gone, or given a role while the visitors are shown?
    pub(crate) fn is_unseen(&self, user: UserId, state: &ServerState) -> bool {
        self.lists.settled() && self.nickname_of(user, state).is_none()
    }
}

impl<R> Group<'_, R> {
    fn unknown() -> Self {
        Self {
            rows: Vec::new(),
            total: None,
        }
    }
}

/// What the names of the dropdowns below start with.
pub(crate) const ROLE_SELECT: &str = "member-role-";

/// The dropdown of the roles to give to a member, by the "+" of their row.
pub(crate) fn role_select(user: UserId) -> SelectId {
    SelectId::new(format!("{ROLE_SELECT}{user}"))
}

/// What a choice of this dropdown sends.
pub(crate) fn give_role(user: UserId, role: RoleId) -> Intent {
    Intent::Admin(AdminIntent::Members(AdminMemberIntent::GiveRole(
        user, role,
    )))
}

fn is_online(state: &ServerState, user: UserId) -> bool {
    state.online_user(user).is_some()
}

fn member_of(ban: &Ban) -> Option<UserId> {
    ban.member.as_ref().map(|member| member.user_id)
}

fn found(query: Option<&MemberQuery>, nickname: &str) -> bool {
    query.is_none_or(|query| matches_nickname(query.as_str(), nickname))
}

/// By the nickname; by the start of the key of who never came, the only
/// thing shown of them.
fn ban_found(query: Option<&MemberQuery>, ban: &Ban) -> bool {
    match (&ban.member, query) {
        (Some(member), query) => found(query, member.nickname.as_str()),
        (None, Some(query)) => {
            let start = query.as_str().trim().to_ascii_lowercase();
            ban.public_key.to_hex().starts_with(&start)
        }
        (None, None) => true,
    }
}

/// Duration of the chosen ban (F41).
pub(crate) fn ban_duration(choice: BanChoice, custom: &str) -> Result<BanDuration, AdminLabel> {
    let seconds = match choice {
        BanChoice::Permanent => return Ok(BanDuration::Permanent),
        BanChoice::Hour => 3_600,
        BanChoice::Day => 86_400,
        BanChoice::Week => 7 * 86_400,
        BanChoice::Month => 30 * 86_400,
        BanChoice::Custom => parse_duration(custom)?,
    };
    BanSeconds::new(seconds)
        .map(|seconds| BanDuration::Temporary { seconds })
        .map_err(|_| AdminLabel::DurationTooLong)
}

/// Duration typed: a number followed by `m` (minutes), `h` (hours), `j` or `d`
/// (days), for example "45m", "2h", "3j" or "3d".
pub(crate) fn parse_duration(text: &str) -> Result<u64, AdminLabel> {
    let invalid = || AdminLabel::DurationInvalid;
    let text = text.trim().to_lowercase();
    let unit = text.chars().last().ok_or_else(invalid)?;
    let factor = match unit {
        'm' => 60,
        'h' => 3_600,
        'j' | 'd' => 86_400,
        _ => return Err(invalid()),
    };
    let count: u64 = text[..text.len() - unit.len_utf8()]
        .trim()
        .parse()
        .map_err(|_| invalid())?;
    match count.checked_mul(factor) {
        Some(0) | None => Err(invalid()),
        Some(seconds) => Ok(seconds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F41: permanent, proposed or typed duration.
    #[test]
    fn ban_durations() {
        assert_eq!(
            ban_duration(BanChoice::Permanent, ""),
            Ok(BanDuration::Permanent)
        );
        let hour = BanDuration::Temporary {
            seconds: BanSeconds::new(3_600).unwrap(),
        };
        assert_eq!(ban_duration(BanChoice::Hour, "ignoré"), Ok(hour));
        assert_eq!(ban_duration(BanChoice::Custom, " 60M "), Ok(hour));
        assert_eq!(parse_duration("3j"), Ok(3 * 86_400));
        assert_eq!(parse_duration("3d"), Ok(3 * 86_400));
        assert_eq!(parse_duration("2h"), Ok(7_200));
        for bad in ["", "h", "0h", "2", "deux h", "5s"] {
            assert!(parse_duration(bad).is_err(), "{bad}");
        }
        assert!(ban_duration(BanChoice::Custom, "5000j").is_err());
    }
}
