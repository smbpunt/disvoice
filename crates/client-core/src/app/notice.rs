//! What the information banner shows, one text at a time (F559): a short one
//! goes before the important ones, which come back after it, the oldest first.
//! The time of a short one only runs while it can be read.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::command::Command;
use super::intent::Intent;
use super::model::AppModel;
use super::states::ServerStates;
use super::view::{AppView, NoticeView};
use crate::i18n::{Lang, Notice, NoticeKind, NoticeText};

/// How long a text of this kind stays; `None`: until it is closed.
fn lasts(kind: NoticeKind) -> Option<Duration> {
    match kind {
        NoticeKind::Success => Some(Duration::from_secs(2)),
        NoticeKind::Information => Some(Duration::from_secs(4)),
        NoticeKind::Failure => Some(Duration::from_secs(5)),
        NoticeKind::Important => None,
    }
}

/// One text of the banner: closing it never closes the one that took its
/// place in the meantime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NoticeId(u64);

/// A text that leaves by itself.
#[derive(Debug, Clone)]
struct Short {
    id: NoticeId,
    notice: Notice,
    left: Duration,
    /// Since when its time runs; `None`: it is stopped.
    since: Option<Instant>,
}

impl Short {
    /// Takes off the time that ran until `now`.
    fn spend(&mut self, now: Instant) {
        if let Some(since) = &mut self.since {
            let ran = now.saturating_duration_since(*since);
            self.left = self.left.saturating_sub(ran);
            *since = now;
        }
    }
}

/// The texts of the banner.
#[derive(Debug, Clone, Default)]
pub(crate) struct NoticeBoard {
    short: Option<Short>,
    /// To be read, the oldest first.
    important: VecDeque<(NoticeId, Notice)>,
    /// The pointer is on the banner.
    hovered: bool,
    posted: u64,
}

impl NoticeBoard {
    /// Says `notice`. An important one already waiting is not said twice.
    pub(crate) fn post(&mut self, notice: Notice) {
        self.posted += 1;
        let id = NoticeId(self.posted);
        match lasts(notice.kind) {
            Some(left) => {
                self.short = Some(Short {
                    id,
                    notice,
                    left,
                    since: None,
                });
            }
            None if self.important.iter().any(|(_, known)| *known == notice) => {}
            None => self.important.push_back((id, notice)),
        }
    }

    /// The text on screen.
    pub(crate) fn shown(&self) -> Option<(NoticeId, &Notice)> {
        let short = self.short.as_ref().map(|short| (short.id, &short.notice));
        let important = self.important.front();
        short.or_else(|| important.map(|(id, notice)| (*id, notice)))
    }

    /// Closes this text, if it is still there.
    pub(crate) fn dismiss(&mut self, id: NoticeId) {
        self.short.take_if(|short| short.id == id);
        self.important.retain(|(known, _)| *known != id);
        self.forget_pointer();
    }

    /// Takes off a text that is no longer true, or that another one says
    /// better.
    pub(crate) fn withdraw(&mut self, notice: &Notice) {
        self.important.retain(|(_, known)| known != notice);
        self.short.take_if(|short| short.notice == *notice);
        self.forget_pointer();
    }

    /// The pointer came on the banner, or left it.
    pub(crate) fn hover(&mut self, hovered: bool) {
        self.hovered = hovered && self.shown().is_some();
    }

    /// Takes off a short text whose time is over.
    pub(crate) fn expire(&mut self, now: Instant) {
        if let Some(short) = &mut self.short {
            short.spend(now);
        }
        self.short.take_if(|short| short.left.is_zero());
        self.forget_pointer();
    }

    /// Whether the banner just drawn can be read: its time runs or stops.
    pub(crate) fn drawn(&mut self, readable: bool, now: Instant) {
        let runs = readable && !self.hovered;
        if let Some(short) = &mut self.short {
            short.spend(now);
            short.since = runs.then_some(now);
        }
    }

    /// When the text on screen leaves by itself, if its time runs.
    pub(crate) fn leaves_in(&self, now: Instant) -> Option<Duration> {
        let short = self.short.as_ref()?;
        let ran = now.saturating_duration_since(short.since?);
        Some(short.left.saturating_sub(ran))
    }

    /// A banner that goes away does not say that the pointer left it.
    fn forget_pointer(&mut self) {
        self.hovered &= self.shown().is_some();
    }
}

impl AppModel {
    /// Says a text in the banner, rendered in each language now.
    pub(crate) fn say<T: NoticeText>(&mut self, text: impl Fn(Lang) -> T) {
        self.tell(Notice::new(text));
    }

    /// Says a text already rendered.
    pub(crate) fn tell(&mut self, notice: Notice) {
        self.notices.post(notice);
    }

    pub(crate) fn dismiss_notice(&mut self, id: NoticeId) -> Vec<Command> {
        self.notices.dismiss(id);
        Vec::new()
    }

    pub(crate) fn hover_notice(&mut self, hovered: bool) -> Vec<Command> {
        self.notices.hover(hovered);
        Vec::new()
    }

    pub(crate) fn notice_view(&self) -> Option<NoticeView> {
        let (id, notice) = self.notices.shown()?;
        Some(NoticeView {
            kind: notice.kind,
            text: notice.text.text(self.lang()).to_owned(),
            dismiss: Intent::DismissNotice(id),
        })
    }

    /// When the banner leaves by itself.
    pub(crate) fn notice_leaves_in(&self) -> Option<Duration> {
        self.notices.leaves_in(self.storage.clock.now())
    }

    /// The next screen to publish. The time of the banner runs while it can be
    /// read there: the window in the foreground, nothing over the banner.
    pub(crate) fn next_view(&mut self, states: &dyn ServerStates) -> AppView {
        let now = self.storage.clock.now();
        self.notices.expire(now);
        let view = self.view(states);
        let readable = self.desktop.foreground && view.notice_in_sight();
        self.notices.drawn(readable, now);
        view
    }
}
