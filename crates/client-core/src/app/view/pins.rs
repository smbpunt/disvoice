//! Pins on screen (F217 to F219): mark and pin notices of a message of the
//! thread, and the list of the right column. "Pin" and "Unpin"
//! are actions of the message (`actions.rs`).

use disvoice_protocol::{ChannelId, ChatMessage, PinState};

use super::super::intent::{CardTarget, Intent};
use super::super::model::AppModel;
use super::super::model::pins::PinsPanel;
use super::super::model::playback::Place;
use super::HistoryView;
use super::excerpt::{ExcerptPart, message_parts};
use super::note::{SeeVideoView, see_video};
use crate::state::{PlacePins, ServerState};

/// Button of the pinned list, in the header of the chat (F218).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinsButton {
    /// Not shown: no pinned message that I can read, or not known yet.
    Hidden,
    /// Shown, the list is closed.
    Closed,
    /// Shown, the list is open.
    Open,
}

/// Pin of a message of the thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessagePinView {
    /// The message is pinned: it carries the mark (F219).
    pub pinned: bool,
    /// "A message was pinned." lines to show under this message
    /// (F219): they are not messages of the channel.
    pub notices: usize,
}

/// Pinned list of the right column (F218).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinsView {
    /// List content.
    pub body: PinsBody,
    /// Bottom of the list: older pinned messages to load, being
    /// loaded, or none.
    pub more: HistoryView,
}

/// Content of the pinned list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinsBody {
    /// First page awaited.
    Loading,
    /// No pinned message: "No pinned message.".
    Empty,
    /// First page refused or lost, nothing more on the way: reopening the
    /// list requests it again.
    Unavailable,
    /// Pinned messages, from most recent to oldest.
    Items(Vec<PinItemView>),
}

/// A pinned message of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinItemView {
    /// Nickname of the author.
    pub author: String,
    /// Card of the author, opened by their nickname (F308).
    pub author_card: CardTarget,
    /// Date and time sent.
    pub time: String,
    /// Start of the text, spoilers hidden (F193).
    pub excerpt: Vec<ExcerptPart>,
    /// Click action: jump to the message (F214).
    pub jump: Intent,
    /// The message is the note of a video that plays (F539).
    pub video: Option<SeeVideoView>,
}

/// Button of the header of `channel`. An open list keeps it, even while its
/// pinned messages are asked again: it is how it closes.
pub(super) fn button(model: &AppModel, state: &ServerState, channel: ChannelId) -> PinsButton {
    if model.side.shown.pins().is_some() {
        return PinsButton::Open;
    }
    match state.place_pins(channel) {
        PlacePins::Any => PinsButton::Closed,
        PlacePins::Nothing | PlacePins::Unknown => PinsButton::Hidden,
    }
}

/// Pin of a message of the displayed thread.
pub(super) fn message_pin(
    model: &AppModel,
    state: &ServerState,
    place: super::super::model::Place,
    message: &ChatMessage,
) -> MessagePinView {
    let (server, channel, _) = place;
    let pinned = message.pin == PinState::Pinned;
    let next = state.first_loaded_after(channel, message.id);
    MessagePinView {
        pinned,
        notices: model
            .side
            .pins
            .notices
            .under((server, channel), message.id, next),
    }
}

/// Open list: the first page awaited, unavailable, empty, or its
/// pinned messages. Without a page and nothing more on the way, it is
/// unavailable. `voice`: the active voice, all servers combined.
pub(super) fn list(
    model: &AppModel,
    panel: &PinsPanel,
    (state, voice): (&ServerState, Option<Place>),
) -> PinsView {
    let waiting = model.side.pins.waiting(panel.place());
    let list = &panel.list;
    let empty = list.messages().next().is_none();
    let body = if (!list.loaded() || empty) && waiting {
        PinsBody::Loading
    } else if !list.loaded() {
        PinsBody::Unavailable
    } else if empty {
        PinsBody::Empty
    } else {
        PinsBody::Items(
            list.messages()
                .map(|message| item(model, panel, (state, voice), message))
                .collect(),
        )
    };
    let more = match list.next_page() {
        Some(_) if waiting => HistoryView::Loading,
        Some(_) => HistoryView::More,
        None => HistoryView::Complete,
    };
    PinsView { body, more }
}

fn item(
    model: &AppModel,
    panel: &PinsPanel,
    (state, voice): (&ServerState, Option<Place>),
    message: &ChatMessage,
) -> PinItemView {
    PinItemView {
        // Its author renamed since the list was read: the current
        // nickname (F280).
        author: state.author_nickname(message).to_string(),
        author_card: CardTarget::new(panel.place().0, message.author_id),
        time: model.zone.format_in(message.created_at, model.lang()),
        excerpt: message_parts(panel.excerpts.get(message.id), state, message, model.lang()),
        jump: Intent::JumpToMessage(message.channel_id, message.id),
        video: see_video((panel.place().0, state), message.id, voice, model.lang()),
    }
}
