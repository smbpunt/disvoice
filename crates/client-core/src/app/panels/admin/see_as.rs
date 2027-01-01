//! The « Voir comme » page (F610): the channel and the role or member chosen,
//! and what the server answered for them. Nothing is worked out here; what may
//! change the answer makes it read again, one request at a time.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    AccessSubject, ChannelId, ExplainedActions, Nickname, SettingsRequest, UserId,
};

use super::super::super::member_lists::{PAUSE, RETRY, left_before};
use crate::servers::RequestError;

/// The page, open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SeeAs {
    channel: ChannelId,
    subject: AccessSubject,
    /// The last member chosen, by the name they then had: they may be away.
    member: Option<(UserId, String)>,
    /// The last answer for this choice.
    answer: Option<Result<ExplainedActions, RequestError>>,
    /// To be read, or read again.
    moved: bool,
    /// Ticket of the request on its way.
    sent: Option<u64>,
    /// No request before.
    pause: Option<Instant>,
}

impl SeeAs {
    pub(crate) fn new(channel: ChannelId, subject: AccessSubject) -> Self {
        Self {
            channel,
            subject,
            member: None,
            answer: None,
            moved: true,
            sent: None,
            pause: None,
        }
    }

    pub(crate) fn channel(&self) -> ChannelId {
        self.channel
    }

    pub(crate) fn subject(&self) -> AccessSubject {
        self.subject
    }

    pub(crate) fn member(&self) -> Option<(UserId, &str)> {
        let member = self.member.as_ref();
        member.map(|(user, name)| (*user, name.as_str()))
    }

    pub(crate) fn answer(&self) -> Option<&Result<ExplainedActions, RequestError>> {
        self.answer.as_ref()
    }

    /// Another channel, or another role or member: read at once.
    pub(crate) fn choose(&mut self, channel: ChannelId, subject: AccessSubject) {
        if (self.channel, self.subject) != (channel, subject) {
            let member = self.member.take();
            *self = Self::new(channel, subject);
            self.member = member;
        }
    }

    /// The name of the member chosen.
    pub(crate) fn names(&mut self, user: UserId, name: String) {
        self.member = Some((user, name));
    }

    /// A member is renamed.
    pub(crate) fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        if let Some((_, name)) = self.member.as_mut().filter(|(known, _)| *known == user) {
            *name = nickname.to_string();
        }
    }

    /// The answer may be another one by now.
    pub(crate) fn moved(&mut self) {
        self.moved = true;
    }

    /// Connected again: nothing that was on its way will be answered.
    pub(crate) fn connected(&mut self) {
        (self.sent, self.pause, self.moved) = (None, None, true);
    }

    /// What to send now, if anything, under this ticket.
    pub(crate) fn next(
        &mut self,
        now: Instant,
        ticket: impl FnOnce() -> u64,
    ) -> Option<(u64, SettingsRequest)> {
        if !self.due_in(now)?.is_zero() {
            return None;
        }
        let ticket = ticket();
        (self.sent, self.moved) = (Some(ticket), false);
        let request = SettingsRequest::ExplainAccess {
            channel_id: self.channel,
            subject: self.subject,
        };
        Some((ticket, request))
    }

    /// What the server explained; that of another choice is ignored.
    pub(crate) fn explained(
        &mut self,
        about: (ChannelId, AccessSubject),
        actions: &ExplainedActions,
        now: Instant,
    ) {
        if about == (self.channel, self.subject) {
            (self.sent, self.pause) = (None, Some(now + PAUSE));
            self.answer = Some(Ok(actions.clone()));
        }
    }

    /// The request `ticket` is refused or lost; one of another choice is
    /// ignored. Asked again after a while.
    pub(crate) fn refused(&mut self, ticket: u64, error: RequestError, now: Instant) {
        if self.sent.take_if(|sent| *sent == ticket).is_none() {
            return;
        }
        self.moved = true;
        self.pause = Some(match error {
            RequestError::Interrupted | RequestError::NotConnected => now + PAUSE,
            error => {
                self.answer = Some(Err(error));
                now + RETRY
            }
        });
    }

    /// Time left before [`SeeAs::next`] has something to send; `None` if
    /// nothing is to come.
    pub(crate) fn due_in(&self, now: Instant) -> Option<Duration> {
        let waits = self.moved && self.sent.is_none();
        waits.then(|| left_before(self.pause, now))
    }
}
