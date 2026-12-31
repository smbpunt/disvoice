//! The two lists as they are gathered, page after page.

use disvoice_protocol::{
    Ban, HistoryState, MemberEvent, MemberFilter, MemberQuery, MemberRequest, OfflineMember,
};

use super::super::intent::MemberList;
use super::pages::{Page, Pages};

/// The two lists, read for the same search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lists {
    pub(crate) query: Option<MemberQuery>,
    pub(crate) offline: Pages<OfflineMember>,
    pub(crate) bans: Pages<Ban>,
}

/// A reading under way: what it has gathered, and how far it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reading {
    pub(super) lists: Lists,
    /// Pages of each list it is to read.
    pub(super) offline: u32,
    pub(super) bans: u32,
}

impl Reading {
    /// Pages read so far.
    pub(super) fn pages(&self) -> u32 {
        self.lists.offline.count() + self.lists.bans.count()
    }

    /// The next page to ask for; `None` once it has them all.
    pub(super) fn request(&self) -> Option<MemberRequest> {
        let (offline, bans) = (&self.lists.offline, &self.lists.bans);
        if offline.count() < self.offline && offline.more() {
            Some(self.lists.page_after(MemberList::Offline))
        } else if bans.count() < self.bans && bans.more() {
            Some(self.lists.page_after(MemberList::Bans))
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
            MemberList::Bans => MemberRequest::FetchBans {
                query,
                after: self.bans.end(),
            },
        }
    }

    pub(super) fn push(&mut self, event: MemberEvent) {
        match event {
            MemberEvent::OfflineMembers {
                members,
                total,
                state,
                ..
            } => self
                .offline
                .push(page(members.into_inner(), total.get(), state)),
            MemberEvent::Bans {
                bans, total, state, ..
            } => self.bans.push(page(bans.into_inner(), total.get(), state)),
            // Never an answer.
            MemberEvent::MembersChanged => {}
        }
    }
}

fn page<R>(rows: Vec<R>, total: u64, state: HistoryState) -> Page<R> {
    Page { rows, total, state }
}
