//! The lists as they are gathered, page after page.

use disvoice_protocol::{
    Ban, HistoryState, MemberEvent, MemberFilter, MemberQuery, MemberRequest, OfflineMember,
    Standing, UserId,
};

use super::super::intent::MemberList;
use super::pages::{Page, Pages};

/// The lists, read for the same search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lists {
    pub(crate) query: Option<MemberQuery>,
    pub(crate) offline: Pages<OfflineMember>,
    /// Those of them who were given no role (F616).
    pub(crate) visitors: Pages<OfflineMember>,
    pub(crate) bans: Pages<Ban>,
}

/// A reading under way: what it has gathered, and how far it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reading {
    pub(super) lists: Lists,
    /// Pages of each list it is to read.
    pub(super) offline: u32,
    pub(super) visitors: u32,
    /// 0: the bans are not for me.
    pub(super) bans: u32,
}

impl Reading {
    /// Pages read so far.
    pub(super) fn pages(&self) -> u32 {
        let lists = &self.lists;
        lists.offline.count() + lists.visitors.count() + lists.bans.count()
    }

    /// The next page to ask for; `None` once it has them all.
    pub(super) fn request(&self) -> Option<MemberRequest> {
        self.next().map(|list| self.lists.page_after(list))
    }

    /// The list whose page comes next.
    pub(super) fn next(&self) -> Option<MemberList> {
        let Lists {
            offline,
            visitors,
            bans,
            ..
        } = &self.lists;
        if offline.count() < self.offline && offline.more() {
            Some(MemberList::Offline)
        } else if visitors.count() < self.visitors && visitors.more() {
            Some(MemberList::Visitors)
        } else if bans.count() < self.bans && bans.more() {
            Some(MemberList::Bans)
        } else {
            None
        }
    }
}

impl Lists {
    /// The request for the page after those at hand.
    pub(super) fn page_after(&self, list: MemberList) -> MemberRequest {
        let query = self.query.clone();
        match list {
            MemberList::Offline => MemberRequest::FetchOfflineMembers {
                query,
                filter: MemberFilter::Everyone,
                after: self.offline.end(),
            },
            MemberList::Visitors => MemberRequest::FetchOfflineMembers {
                query,
                filter: MemberFilter::Visitors,
                after: self.visitors.end(),
            },
            MemberList::Bans => MemberRequest::FetchBans {
                query,
                after: self.bans.end(),
            },
        }
    }

    /// Is there a page after those at hand?
    pub(crate) fn more(&self, list: MemberList) -> bool {
        match list {
            MemberList::Offline => self.offline.more(),
            MemberList::Visitors => self.visitors.more(),
            MemberList::Bans => self.bans.more(),
        }
    }

    /// The page asked for `list`.
    pub(super) fn push(&mut self, list: MemberList, event: MemberEvent) {
        match event {
            MemberEvent::OfflineMembers {
                members,
                total,
                state,
                ..
            } => {
                let page = page(members.into_inner(), total.get(), state);
                match list {
                    MemberList::Visitors => self.visitors.push(page),
                    MemberList::Offline | MemberList::Bans => self.offline.push(page),
                }
            }
            MemberEvent::Bans {
                bans, total, state, ..
            } => self.bans.push(page(bans.into_inner(), total.get(), state)),
            // Never an answer.
            MemberEvent::MembersChanged => {}
        }
    }

    /// `user` has other roles: whoever becomes a visitor, or stops being one,
    /// changes list at once.
    pub(super) fn ranked(
        &mut self,
        user: UserId,
        standing: &Standing,
        visitor: impl Fn(&Standing) -> bool,
    ) {
        let mut before = None;
        for pages in [&mut self.offline, &mut self.visitors] {
            let mut rows = pages.rows_mut().iter_mut();
            if let Some(row) = rows.find(|row| row.user_id == user) {
                let told = std::mem::replace(&mut row.standing, standing.clone());
                before = Some((visitor(&told), row.clone()));
            }
        }
        match before {
            Some((true, _)) if !visitor(standing) => self.visitors.leaves(&user),
            Some((false, row)) if visitor(standing) => self.visitors.enters(row),
            Some(_) | None => {}
        }
    }
}

fn page<R>(rows: Vec<R>, total: u64, state: HistoryState) -> Page<R> {
    Page { rows, total, state }
}
