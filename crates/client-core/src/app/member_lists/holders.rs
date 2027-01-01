//! The offline members who have a role (F592), for its settings: all of them,
//! read page after page whatever the "Members" tab read, and again when they
//! move. One request at a time, at the same pace as the lists of that tab;
//! neither network nor clock here either.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    MemberEvent, MemberFilter, MemberRequest, Nickname, OfflineMember, Standing, UserId,
};

use super::pages::{Page, Pages};
use super::{PAUSE, PAUSE_PER_PAGE, RETRY, left_before};
use crate::servers::RequestError;

/// What is known of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// Not all read yet.
    Running,
    /// Everybody is there.
    Whole,
    /// The last reading failed.
    Failed,
}

/// Those who have a role, connected ones apart: they are in the state of the
/// server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoleHolders {
    filter: MemberFilter,
    /// The last whole reading.
    whole: Option<Vec<OfflineMember>>,
    /// The reading under way.
    pages: Option<Pages<OfflineMember>>,
    /// To be read again, once that one is over.
    moved: bool,
    failed: bool,
    /// Ticket of the request on its way.
    sent: Option<u64>,
    /// No request before.
    pause: Option<Instant>,
}

impl RoleHolders {
    /// Those of this filter, to be read.
    pub(crate) fn new(filter: MemberFilter) -> Self {
        Self {
            filter,
            whole: None,
            pages: None,
            moved: true,
            failed: false,
            sent: None,
            pause: None,
        }
    }

    pub(crate) fn filter(&self) -> MemberFilter {
        self.filter
    }

    /// Those at hand: the last whole reading, otherwise what the first one has
    /// gathered so far.
    pub(crate) fn rows(&self) -> &[OfflineMember] {
        match (&self.whole, &self.pages) {
            (Some(rows), _) => rows,
            (None, Some(pages)) => pages.rows(),
            (None, None) => &[],
        }
    }

    pub(crate) fn reading(&self) -> Reading {
        if self.failed {
            Reading::Failed
        } else if self.whole.is_some() {
            Reading::Whole
        } else {
            Reading::Running
        }
    }

    /// Someone may have joined the list, or left it.
    pub(crate) fn moved(&mut self) {
        self.moved = true;
    }

    /// Connected again: nothing that was on its way will be answered.
    pub(crate) fn connected(&mut self) {
        (self.sent, self.pages, self.pause) = (None, None, None);
        self.moved = true;
    }

    /// A member is renamed.
    pub(crate) fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        self.correct(user, |row| row.nickname.clone_from(nickname));
    }

    /// A member has other roles: they may have joined the list, or left it.
    pub(crate) fn ranked(&mut self, user: UserId, standing: &Standing) {
        self.correct(user, |row| row.standing.clone_from(standing));
        self.moved = true;
    }

    /// Changes the row of `user`, if there is one. A page on its way may have
    /// been read before the change.
    fn correct(&mut self, user: UserId, change: impl Fn(&mut OfflineMember)) {
        let pages = self.pages.as_mut().map(Pages::rows_mut);
        let whole = self.whole.as_deref_mut();
        let rows = pages.into_iter().chain(whole).flatten();
        rows.filter(|row| row.user_id == user).for_each(change);
        self.moved |= self.sent.is_some();
    }

    /// What to send now, if anything, under this ticket.
    pub(crate) fn next(
        &mut self,
        now: Instant,
        ticket: impl FnOnce() -> u64,
    ) -> Option<(u64, MemberRequest)> {
        if !self.due_in(now)?.is_zero() {
            return None;
        }
        if self.pages.is_none() {
            self.moved = false;
        }
        let pages = self.pages.get_or_insert_default();
        let request = MemberRequest::FetchOfflineMembers {
            query: None,
            filter: self.filter,
            after: pages.end(),
        };
        let ticket = ticket();
        self.sent = Some(ticket);
        Some((ticket, request))
    }

    /// The answer to the request `ticket`; an older one is ignored.
    pub(crate) fn answered(
        &mut self,
        ticket: u64,
        answer: Result<MemberEvent, RequestError>,
        now: Instant,
    ) {
        if self.sent.take_if(|sent| *sent == ticket).is_none() {
            return;
        }
        match answer {
            Ok(MemberEvent::OfflineMembers {
                members,
                total,
                state,
                ..
            }) => {
                let pages = self.pages.get_or_insert_default();
                let (rows, total) = (members.into_inner(), total.get());
                pages.push(Page { rows, total, state });
                let read = PAUSE_PER_PAGE * pages.count();
                if pages.more() {
                    self.pause = Some(now + PAUSE_PER_PAGE);
                } else {
                    let pages = std::mem::take(pages);
                    self.whole = Some(pages.rows().to_vec());
                    self.pages = None;
                    self.failed = false;
                    self.pause = Some(now + PAUSE.max(read));
                }
            }
            // Connected again, it is read from the start.
            Err(RequestError::Interrupted | RequestError::NotConnected) => {
                self.connected();
                self.pause = Some(now + PAUSE);
            }
            Ok(MemberEvent::Bans { .. } | MemberEvent::MembersChanged) | Err(_) => {
                (self.pages, self.failed, self.moved) = (None, true, true);
                self.pause = Some(now + RETRY);
            }
        }
    }

    /// Time left before [`RoleHolders::next`] has something to send; `None` if
    /// nothing is to come.
    pub(crate) fn due_in(&self, now: Instant) -> Option<Duration> {
        let waits = self.sent.is_none() && (self.moved || self.pages.is_some());
        waits.then(|| left_before(self.pause, now))
    }
}
