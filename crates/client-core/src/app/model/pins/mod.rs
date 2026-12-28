//! Pinned messages (F217 to F219), model side: list open in the
//! right column and its pages, "Pin" and "Unpin" actions,
//! refusals, and pin lines of the thread. What is readable is decided by
//! the server: the list only shows what it returns or announces.

mod events;
mod notices;
mod sync;

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode, HistoryMode, MessageId, PinState};

use super::super::command::{Command, Purpose};
use super::super::intent::PinIntent;
use super::super::states::ServerStates;
use super::bodies::excerpts::Excerpts;
use super::bodies::marked::marked;
use super::side::Side;
use super::{AppModel, Slot};
use crate::i18n::{ConnectionText, PinsLabel, PinsText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::shown::written;
use crate::state::{PinCursor, PinList, PinRequests, PlaceInfo};
use notices::PinNotices;

/// Pinned list of a chat, open in the right column (F218).
#[derive(Debug, Clone)]
pub(crate) struct PinsPanel {
    server: ServerId,
    channel: ChannelId,
    pub(crate) list: PinList,
    /// Channel history setting at the last request: if it changes,
    /// what the reader can read changes, the list is requested again (F55).
    history: Option<HistoryMode>,
    /// A change arrived while a page was on its way: the
    /// first page will be requested again on its arrival or refusal.
    reload_due: bool,
    pub(crate) excerpts: Excerpts,
}

impl PinsPanel {
    /// Server and channel of the list.
    pub(crate) fn place(&self) -> (ServerId, ChannelId) {
        (self.server, self.channel)
    }
}

/// What the model keeps of the pinned messages outside the open list.
#[derive(Debug, Clone, Default)]
pub(crate) struct PinMemory {
    /// Pages requested and not yet received, per connection.
    requests: HashMap<ServerId, PinRequests>,
    /// Pin lines of the displayed thread (F219).
    pub(crate) notices: PinNotices,
}

impl PinMemory {
    /// The displayed thread changed, or its window is replaced (jump, return
    /// to the latest messages, reload): no line any more.
    pub(in super::super) fn thread_changed(&mut self) {
        self.notices.clear();
    }

    /// Is a page awaited for this channel of this server?
    pub(crate) fn waiting(&self, (server, channel): (ServerId, ChannelId)) -> bool {
        self.requests
            .get(&server)
            .is_some_and(|requests| requests.waiting(channel))
    }
}

impl AppModel {
    /// Action on the pinned messages of the displayed channel (F217, F218).
    pub(super) fn pins_intent(
        &mut self,
        action: PinIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            PinIntent::Toggle => self.toggle_pins(states),
            PinIntent::More => self.more_pins(),
            PinIntent::Pin(id) => self.set_pin(id, PinState::Pinned),
            PinIntent::Unpin(id) => self.set_pin(id, PinState::Unpinned),
        }
    }

    /// Header button: the displayed chat's list opens in place
    /// of the members and its most recent pinned messages are requested; open,
    /// it closes (F218). Reopened after a failure, it is requested again.
    /// Without any pinned message, there is no button and nothing opens.
    fn toggle_pins(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.side.shown.pins().is_some() {
            self.side.shown = Side::Members;
            return Vec::new();
        }
        let Some((server, channel)) = self.chat_shown(states) else {
            return Vec::new();
        };
        if self.nothing_pinned((server, channel), states) {
            return Vec::new();
        }
        self.show_side(Side::Pins(Box::new(PinsPanel {
            server,
            channel,
            list: PinList::default(),
            history: states
                .state(server)
                .and_then(|state| state.channel_history(channel)),
            reload_due: false,
            excerpts: Excerpts::default(),
        })));
        self.request_pins(None).into_iter().collect()
    }

    /// Pinned messages older than those of the list, if some remain and
    /// no page is awaited.
    fn more_pins(&mut self) -> Vec<Command> {
        let Some(panel) = self.side.shown.pins() else {
            return Vec::new();
        };
        match panel.list.next_page() {
            Some(oldest) if !self.side.pins.waiting(panel.place()) => {
                self.request_pins(Some(oldest)).into_iter().collect()
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// Requests a page of the open list, server connected. A
    /// first page sent now takes into account any change
    /// already announced: no new request due.
    pub(super) fn request_pins(&mut self, cursor: PinCursor) -> Option<Command> {
        let (server, channel) = self.side.shown.pins()?.place();
        if !self.slot(server).is_some_and(Slot::is_online) {
            return None;
        }
        if let (None, Some(panel)) = (cursor, self.side.shown.pins_mut()) {
            panel.reload_due = false;
        }
        let requests = self.side.pins.requests.entry(server).or_default();
        requests.sent(channel, cursor);
        Some(Command::Request {
            server,
            message: ClientMessage::FetchPins {
                channel_id: channel,
                before: cursor,
            },
            purpose: Purpose::Pins(channel, cursor),
        })
    }

    /// "Pin" or "Unpin" a message of the displayed channel
    /// (F217). The button is only shown to admins, but it is the server
    /// that judges: nothing is refused here, not even a 51st pinned message.
    fn set_pin(&mut self, message_id: MessageId, pin: PinState) -> Vec<Command> {
        let Some((server, _)) = self.current() else {
            return Vec::new();
        };
        if !self.slot(server).is_some_and(Slot::is_online) {
            return Vec::new();
        }
        let message = match pin {
            PinState::Pinned => ClientMessage::PinMessage { message_id },
            PinState::Unpinned => ClientMessage::UnpinMessage { message_id },
        };
        vec![Command::Request {
            server,
            message,
            purpose: Purpose::Pin(pin),
        }]
    }

    /// Refusal of a pinned-messages request: the limit of F217 with its
    /// text, the others with their reason. A refused page is no longer
    /// awaited; the list, if it was awaiting its first page, says
    /// it is unavailable.
    pub(super) fn pins_refused(
        &mut self,
        server: ServerId,
        purpose: &Purpose,
        error: &RequestError,
    ) -> Vec<Command> {
        let zone = self.zone;
        let reason = |lang| ConnectionText::Request(error.clone(), zone).text(lang);
        let (notice, commands) = match (purpose, error) {
            (Purpose::Pin(_), RequestError::Rejected(ErrorCode::PinLimitReached)) => (
                Translated::new(|lang| PinsLabel::LimitReached.text(lang).to_owned()),
                Vec::new(),
            ),
            (Purpose::Pin(PinState::Pinned), _) => (
                Translated::new(|lang| PinsText::PinFailed(reason(lang)).text(lang)),
                Vec::new(),
            ),
            (Purpose::Pin(PinState::Unpinned), _) => (
                Translated::new(|lang| PinsText::UnpinFailed(reason(lang)).text(lang)),
                Vec::new(),
            ),
            (Purpose::Pins(channel, cursor), _) => {
                let commands = self.page_refused(server, (*channel, *cursor), error);
                let shown = self.side.shown.pins().map(PinsPanel::place);
                if shown != Some((server, *channel)) {
                    return commands;
                }
                let notice = Translated::new(|lang| PinsText::ListFailed(reason(lang)).text(lang));
                (notice, commands)
            }
            (_, _) => return Vec::new(),
        };
        self.notice = Some(notice);
        commands
    }

    /// Draws the excerpts of the open list's pinned messages, before each
    /// published screen (F193, F200).
    pub(super) fn sync_pin_excerpts(&mut self, states: &dyn ServerStates) {
        let Some(panel) = self.side.shown.pins_mut() else {
            return;
        };
        let Some(state) = states.state(panel.server) else {
            return;
        };
        let formatting = state.place(panel.channel).map(PlaceInfo::formatting);
        if let Some(formatting) = formatting {
            // From the marked source: a rename parses nothing (F281).
            panel.excerpts.sync(
                formatting,
                panel.list.messages().map(|message| {
                    let (body, spans) = written(&message.content);
                    (message.id, marked(body, spans))
                }),
            );
        }
    }
}
