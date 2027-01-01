//! Offline members and bans of the "Members" tab (F584): the pages shown, and
//! when they are read again.
//!
//! The lists move while they are shown. An event only says that they did; the
//! pages shown are then asked again one by one and replace the former ones as
//! a block. One request at a time, whatever asks for it: a reading, "See
//! more" or a search. An event received while a reading runs starts another
//! one after it, never too soon. Neither network nor clock here: the time
//! comes as a parameter, and [`MemberLists::next`] says what to send.

#[cfg(test)]
pub(crate) mod fake;
mod pages;
mod reading;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    AvatarId, BanExpiry, MemberEvent, MemberQuery, MemberRequest, Nickname, Standing, Timestamp,
    UserId,
};

pub(crate) use reading::Lists;
use reading::Reading;

use super::intent::MemberList;
use crate::servers::RequestError;

/// Least time between two readings.
const PAUSE: Duration = Duration::from_secs(1);
/// The same for each page read: the server slows down a session that sends
/// more than ten messages a second, and the other gestures come first.
const PAUSE_PER_PAGE: Duration = Duration::from_millis(200);
/// A ban whose end has passed here and that the server still gives: its clock
/// is late on ours.
const LATE_CLOCK: Duration = Duration::from_secs(30);

/// Do the lists have to be read again?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    Nothing,
    /// They moved: after the pause.
    Moved,
    /// Someone waits for them: tab shown, search, "Retry", server back.
    Asked,
}

/// What a request on its way is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Reading,
    More(MemberList),
}

/// The lists of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberLists {
    /// The search typed; the lists shown may still be those of another one.
    query: Option<MemberQuery>,
    /// `None` until a first reading has ended.
    shown: Option<Lists>,
    reading: Option<Reading>,
    /// Lists that wait for a page after those shown, in their order.
    more: Vec<MemberList>,
    need: Need,
    /// The request on its way, by its ticket.
    sent: Option<(u64, Step)>,
    failed: Option<RequestError>,
    /// No reading for a move before.
    pause: Option<Instant>,
    /// No reading at all before: fast typing does not flood the server.
    breath: Option<Instant>,
    /// Changes with the rows at hand.
    revision: u64,
    /// Date of the end of the last reading, or of its failure.
    read_at: Option<Timestamp>,
}

impl Default for MemberLists {
    fn default() -> Self {
        Self {
            query: None,
            shown: None,
            reading: None,
            more: Vec::new(),
            need: Need::Asked,
            sent: None,
            failed: None,
            pause: None,
            breath: None,
            revision: 0,
            read_at: None,
        }
    }
}

impl MemberLists {
    /// The lists at hand, those of an earlier search included.
    pub(crate) fn shown(&self) -> Option<&Lists> {
        self.shown.as_ref()
    }

    /// Number of the rows at hand: another one when a page changed them.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Are the lists shown those of the search typed?
    pub(crate) fn answers_search(&self) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|lists| lists.query == self.query)
    }

    /// Is this list waiting for its next page?
    pub(crate) fn reads_more(&self, list: MemberList) -> bool {
        self.failed.is_none() && self.more.contains(&list)
    }

    /// Why the last request failed.
    pub(crate) fn failed(&self) -> Option<&RequestError> {
        self.failed.as_ref()
    }

    /// Nothing is awaited: who is not in the lists is not there.
    pub(crate) fn settled(&self) -> bool {
        self.sent.is_none()
            && self.reading.is_none()
            && self.need == Need::Nothing
            && self.failed.is_none()
            && self.answers_search()
    }

    /// The search typed: another one starts from the first page.
    pub(crate) fn search(&mut self, query: Option<MemberQuery>) {
        if self.query == query {
            return;
        }
        self.query = query;
        self.more.clear();
        self.ask();
    }

    /// The lists moved.
    pub(crate) fn moved(&mut self) {
        if self.need == Need::Nothing {
            self.need = Need::Moved;
        }
    }

    /// Someone waits for them: read again as soon as possible. A request on
    /// its way is still awaited, one at a time.
    pub(crate) fn ask(&mut self) {
        self.reading = None;
        self.failed = None;
        self.need = Need::Asked;
    }

    /// Connected again: nothing that was on its way will be answered.
    pub(crate) fn connected(&mut self) {
        self.sent = None;
        (self.pause, self.breath) = (None, None);
        self.ask();
    }

    /// "See more" under this list.
    pub(crate) fn see_more(&mut self, list: MemberList) {
        let more = self.answers_search()
            && self.shown.as_ref().is_some_and(|lists| match list {
                MemberList::Offline => lists.offline.more(),
                MemberList::Bans => lists.bans.more(),
            });
        if more && !self.more.contains(&list) {
            self.more.push(list);
        }
    }

    /// What to send now, if anything, under this ticket.
    pub(crate) fn next(
        &mut self,
        (now, date): (Instant, Timestamp),
        ticket: impl FnOnce() -> u64,
    ) -> Option<(u64, MemberRequest)> {
        if self.sent.is_some() {
            return None;
        }
        let ended = self.ban_ends_in(date).is_some_and(|left| left.is_zero());
        if ended && self.reading.is_none() {
            self.moved();
        }
        if self.reading.is_none() && self.reading_in(now).is_some_and(|left| left.is_zero()) {
            self.start();
        }
        let (step, request) = match &self.reading {
            Some(reading) => (Step::Reading, reading.request()?),
            None => {
                let (list, lists) = self.page_to_add()?;
                (Step::More(list), lists.page_after(list))
            }
        };
        let pages = self.reading.as_ref().map_or(0, Reading::pages);
        self.breath = Some(now + PAUSE_PER_PAGE * (pages + 1));
        let ticket = ticket();
        self.sent = Some((ticket, step));
        Some((ticket, request))
    }

    /// The answer to the request `ticket`; an older one is ignored.
    pub(crate) fn answered(
        &mut self,
        ticket: u64,
        answer: Result<MemberEvent, RequestError>,
        (now, date): (Instant, Timestamp),
    ) {
        let Some((_, step)) = self.sent.take_if(|(sent, _)| *sent == ticket) else {
            return;
        };
        match (answer, step) {
            (Err(error), _) => self.refused(error, now, date),
            (Ok(event), Step::More(list)) => {
                self.more.retain(|waiting| *waiting != list);
                self.revision += 1;
                if let Some(lists) = self.shown.as_mut() {
                    lists.push(event);
                }
            }
            // The reading may have been given up since.
            (Ok(event), Step::Reading) => {
                if let Some(mut reading) = self.reading.take() {
                    reading.lists.push(event);
                    if reading.request().is_some() {
                        self.reading = Some(reading);
                    } else {
                        self.end(reading, now, date);
                    }
                }
            }
        }
    }

    /// Time left before [`MemberLists::next`] may have something to send for a
    /// reading or the end of a ban.
    pub(crate) fn due_in(&self, now: Instant, date: Timestamp) -> Option<Duration> {
        if self.sent.is_some() {
            return None;
        }
        let ban = self.ban_ends_in(date);
        // The reading it asks for waits for the pause too.
        let ban = ban.map(|left| left.max(left_before(self.pause.max(self.breath), now)));
        [self.reading_in(now), ban].into_iter().flatten().min()
    }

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

    /// A member has other roles, or is protected otherwise.
    pub(crate) fn ranked(&mut self, user: UserId, standing: &Standing) {
        for lists in self.lists_at_hand() {
            let mut members = lists.offline.rows_mut().iter_mut();
            if let Some(row) = members.find(|row| row.user_id == user) {
                row.standing.clone_from(standing);
            }
        }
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
            let members = lists.offline.rows_mut().iter_mut();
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

    /// Time left before a reading; `None` if none is to come.
    fn reading_in(&self, now: Instant) -> Option<Duration> {
        let from = match self.need {
            Need::Nothing => return None,
            Need::Moved => self.pause.max(self.breath),
            Need::Asked => self.breath,
        };
        Some(left_before(from, now))
    }

    /// Time left before the first end of a ban shown. One already passed at
    /// the last reading is asked again later.
    fn ban_ends_in(&self, date: Timestamp) -> Option<Duration> {
        let read_at = self.read_at?;
        let ends = self.shown.as_ref()?.bans.rows().iter();
        let ends = ends.filter_map(|ban| match ban.expiry {
            BanExpiry::Permanent => None,
            BanExpiry::Until { at } if at > read_at => Some(at.0),
            BanExpiry::Until { .. } => {
                Some(read_at.0.saturating_add(LATE_CLOCK.as_millis() as i64))
            }
        });
        let left = ends.min()?.saturating_sub(date.0);
        Some(Duration::from_millis(u64::try_from(left).unwrap_or(0)))
    }

    /// A reading starts: as many pages as those shown, or the first ones of
    /// another search.
    fn start(&mut self) {
        let same = self.shown.as_ref().filter(|_| self.answers_search());
        let pages = |count: Option<u32>| count.unwrap_or(1).max(1);
        self.reading = Some(Reading {
            offline: pages(same.map(|lists| lists.offline.count())),
            bans: pages(same.map(|lists| lists.bans.count())),
            lists: Lists {
                query: self.query.clone(),
                ..Lists::default()
            },
        });
        self.need = Need::Nothing;
    }

    /// The pages read replace those shown, as a block.
    fn end(&mut self, reading: Reading, now: Instant, date: Timestamp) {
        let pages = reading.pages();
        self.shown = Some(reading.lists);
        self.revision += 1;
        self.failed = None;
        self.read_at = Some(date);
        self.pause = Some(now + PAUSE.max(PAUSE_PER_PAGE * pages));
    }

    /// A page that is to follow those shown.
    fn page_to_add(&self) -> Option<(MemberList, &Lists)> {
        let list = *self.more.first().filter(|_| self.failed.is_none())?;
        Some((list, self.shown.as_ref()?))
    }

    /// The reading or the page is given up; a cut link says nothing, the
    /// lists are asked again once it is back.
    fn refused(&mut self, error: RequestError, now: Instant, date: Timestamp) {
        self.reading = None;
        self.pause = Some(now + PAUSE);
        self.read_at = Some(date);
        match error {
            // Not settled until then: who left meanwhile is not gone.
            RequestError::Interrupted | RequestError::NotConnected => {
                self.more.clear();
                self.need = Need::Asked;
            }
            RequestError::UnknownServer
            | RequestError::StillRunning
            | RequestError::Reserved
            | RequestError::Inconsistent
            | RequestError::Rejected(_) => self.failed = Some(error),
        }
    }
}

/// Time left before `from`.
fn left_before(from: Option<Instant>, now: Instant) -> Duration {
    from.map_or(Duration::ZERO, |from| from.saturating_duration_since(now))
}
