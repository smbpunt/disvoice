//! Displayed chat thread (F214, F35), in pure logic: whether it is at the bottom, the
//! message targeted by the last jump, and the scroll requested of
//! the interface. The loaded messages are the channel window in
//! the server state; the thread only looks at it.
//!
//! The thread's place has only one source: what the interface reports of it,
//! attached to the last requested scroll. Between a request and its
//! report, the thread is assumed to be where the request puts it (at the bottom, or on a
//! message, hence scrolled up); a report from before the request is ignored.

use disvoice_protocol::{ChannelId, MessageId};

use crate::servers::ServerId;
use crate::state::WindowPlace;

/// Scroll that the interface applies once, when its number changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollOrder {
    /// Increasing number of the request.
    pub serial: u64,
    /// Where to go.
    pub to: ScrollTo,
}

/// Destination of a requested scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollTo {
    /// Bottom of the thread.
    Bottom,
    /// This message, at the top of the visible area.
    Message(MessageId),
}

/// Is the thread at the bottom?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reading {
    /// At the bottom: a message that arrives is read there.
    #[default]
    Bottom,
    /// Scrolled up, or placed on a message: nothing moves and nothing is read.
    Above,
}

/// Thread place reported by the interface, after the requested scroll
/// number `serial` (the last one it applied).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollReport {
    /// Number of the last requested scroll applied.
    pub serial: u64,
    /// At the bottom or not.
    pub reading: Reading,
}

/// Message targeted by a jump.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Focus {
    /// Aucun.
    #[default]
    Nothing,
    /// Page `around` awaited; the message highlighted before the jump
    /// stays so if the jump is refused.
    Awaiting {
        target: MessageId,
        previous: Option<MessageId>,
    },
    /// Highlighted until the next jump or the return to the bottom.
    Shown(MessageId),
}

/// Displayed chat thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Thread {
    /// Channel whose thread this is; any other displayed chat starts again at the bottom.
    channel: Option<(ServerId, ChannelId)>,
    focus: Focus,
    reading: Reading,
    /// Next page requested after this message ("Load the next
    /// messages"): on its arrival, the thread places itself at its start.
    newer_from: Option<MessageId>,
    /// Last scroll requested of the interface.
    order: Option<ScrollOrder>,
    /// Number of the last scroll, never reset to zero.
    serial: u64,
}

impl Thread {
    /// Channel whose thread this is.
    pub(crate) fn channel(&self) -> Option<(ServerId, ChannelId)> {
        self.channel
    }

    /// Another chat is displayed (or the same, reopened): it displays
    /// its latest messages, without highlighting (F214).
    pub(crate) fn reset(&mut self, channel: Option<(ServerId, ChannelId)>) {
        self.channel = channel;
        self.back_to_latest();
    }

    /// The messages were replaced (reconnection, refreshed view): the
    /// thread is no longer that of any channel, it will start again at the bottom.
    pub(crate) fn forget(&mut self) {
        self.channel = None;
    }

    /// Jump to a loaded message: the thread scrolls to it and
    /// highlights it.
    pub(crate) fn show(&mut self, target: MessageId) {
        self.focus = Focus::Shown(target);
        self.reveal(target);
    }

    /// Jump to a message to load: the page `around` is awaited, the
    /// thread does not move yet.
    pub(crate) fn await_target(&mut self, target: MessageId) {
        self.newer_from = None;
        self.focus = Focus::Awaiting {
            target,
            previous: self.focused(),
        };
    }

    /// A page arrived: is the awaited message in it? The thread
    /// then places itself on it.
    pub(crate) fn page_arrived(&mut self, loaded: impl Fn(MessageId) -> bool) {
        if let Focus::Awaiting { target, .. } = self.focus
            && loaded(target)
        {
            self.show(target);
        }
    }

    /// The jump to `target` is refused (`not_found`): the thread stays where it
    /// is, with the highlighting from before.
    pub(crate) fn jump_failed(&mut self, target: MessageId) {
        if let Focus::Awaiting {
            target: awaited,
            previous,
        } = self.focus
            && awaited == target
        {
            self.focus = previous.map_or(Focus::Nothing, Focus::Shown);
        }
    }

    /// Next page requested after `from`.
    pub(crate) fn newer_requested(&mut self, from: MessageId) {
        self.newer_from = Some(from);
    }

    /// Message after which the next page is awaited.
    pub(crate) fn newer_from(&self) -> Option<MessageId> {
        self.newer_from
    }

    /// The next page arrived (or will not come any more): the thread places itself
    /// on its first message, if there is one.
    pub(crate) fn newer_arrived(&mut self, first: Option<MessageId>) {
        self.newer_from = None;
        if let Some(first) = first {
            self.reveal(first);
        }
    }

    /// The thread places itself on this message, at the top of the visible area, without
    /// highlighting it.
    fn reveal(&mut self, target: MessageId) {
        self.newer_from = None;
        self.reading = Reading::Above;
        self.scroll(ScrollTo::Message(target));
    }

    /// Return to the latest messages: button or sent message (F214).
    pub(crate) fn back_to_latest(&mut self) {
        self.focus = Focus::Nothing;
        self.newer_from = None;
        self.reading = Reading::Bottom;
        self.scroll(ScrollTo::Bottom);
    }

    /// The interface says where the thread is; returns `true` if it just arrived at the
    /// bottom. A report from before the last requested scroll is ignored.
    pub(crate) fn scrolled(&mut self, report: ScrollReport) -> bool {
        if report.serial != self.serial {
            return false;
        }
        let arrived = report.reading == Reading::Bottom && self.reading == Reading::Above;
        self.reading = report.reading;
        arrived
    }

    /// Are the latest messages in view: thread at the bottom, window
    /// at the latest messages? Only then is a message read (F35).
    pub(crate) fn sees_latest(&self, window: WindowPlace) -> bool {
        self.reading == Reading::Bottom && window == WindowPlace::Latest
    }

    /// Highlighted message.
    pub(crate) fn focused(&self) -> Option<MessageId> {
        match self.focus {
            Focus::Shown(id) => Some(id),
            Focus::Awaiting { previous, .. } => previous,
            Focus::Nothing => None,
        }
    }

    /// Message whose page `around` is awaited.
    pub(crate) fn awaiting(&self) -> Option<MessageId> {
        match self.focus {
            Focus::Awaiting { target, .. } => Some(target),
            Focus::Shown(_) | Focus::Nothing => None,
        }
    }

    /// Last scroll requested.
    pub(crate) fn order(&self) -> Option<ScrollOrder> {
        self.order
    }

    fn scroll(&mut self, to: ScrollTo) {
        self.serial += 1;
        self.order = Some(ScrollOrder {
            serial: self.serial,
            to,
        });
    }
}

#[cfg(test)]
mod tests;
