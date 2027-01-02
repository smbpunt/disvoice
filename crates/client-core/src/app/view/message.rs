//! One message of the displayed chat, ready to draw: author, date and time
//! (F31), text or note of a playback (F539), marks, actions, files, preview
//! and reactions.

use disvoice_protocol::{ChatMessage, MessageContent, MessageId, PinState};

use super::super::intent::CardTarget;
use super::super::model::playback::{Place as Voice, Together};
use super::super::model::replies::notifies_me;
use super::super::model::{AppModel, Place};
use super::actions::{self, MessageActionView, Standing};
use super::note::{self, NoteView};
use super::reactions::ReactionsView;
use super::rich::{Marks, RichText, rich_text};
use super::{marks, reactions, replies};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;
use crate::app::palette::NamedColor;
use crate::i18n::VersionText;
use crate::state::ServerState;
use crate::state::rights::{ChannelAction, MessageGesture};
use crate::state::shown::{Shown, written};

/// Message (F31, F33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    /// Message.
    pub id: MessageId,
    /// Nickname of the author.
    pub author: String,
    /// Color of their highest role (F617); `None` if the server told no such
    /// role.
    pub author_color: Option<NamedColor>,
    /// Initials of the author, beside the message (F300).
    pub author_monogram: Monogram,
    /// Picture of the author, once in memory (F300).
    pub author_photo: Option<PhotoKey>,
    /// Card of the author, opened by their avatar or nickname (F308).
    pub author_card: CardTarget,
    /// Date and time sent.
    pub time: String,
    /// Displayed text: as written, each mention span with the current
    /// nickname (F281), or the sentence of the note of a playback with its
    /// link (F539); what "Copy text" copies. Empty for a message of a kind this
    /// version does not know: its [`Self::text`] says so.
    pub body: String,
    /// The same text ready to draw (F190 to F202): formatted, or raw
    /// if the channel has no formatting (F200), with its links, its
    /// hidden or revealed spoilers and its mentions outside code (F112,
    /// F198).
    pub text: RichText,
    /// Sentence of the note of a playback, in place of the text (F539).
    pub note: Option<NoteView>,
    /// The message mentions me, or replies to one of my messages if the box
    /// of F216 is ticked: it is highlighted (F115, F215).
    pub mentions_me: bool,
    /// Line of the quoted message, if the message is a reply (F212, F213).
    pub quote: Option<super::QuoteView>,
    /// Shows "edited".
    pub edited: bool,
    /// Message of the user.
    pub own: bool,
    /// Actions of the hover bar, before "…": the permitted actions that
    /// have a place in the bar, in menu order (F226). "Reply" stays
    /// during the editing of a message, where it does nothing: hiding it
    /// would change every message of the thread at once.
    pub bar: Vec<MessageActionView>,
    /// Every permitted action, in menu order, while the menu of this
    /// message is open (F226, F227); `None` otherwise.
    pub menu: Option<Vec<MessageActionView>>,
    /// Being edited in the composer.
    pub editing: bool,
    /// Message targeted by the last jump, highlighted (F214).
    pub focused: bool,
    /// Pills (F206 to F210).
    pub reactions: ReactionsView,
    /// Pin mark and lines (F217, F219).
    pub pin: super::MessagePinView,
    /// Its images and other files (F240 to F243).
    pub attachments: super::AttachmentsView,
    /// Preview of its first link, if it shows (F384 to F386, F393).
    pub link_preview: Option<super::LinkPreviewView>,
    /// « Vu » or « Vu par … » under the last of my messages another read
    /// (F328).
    pub seen: Option<String>,
    /// Discreet lines of a group under this message, never kept in the
    /// history (F320).
    pub notices: Vec<String>,
}

/// One message of the chat `place`, as `marks` and `together` say of it;
/// `voice` is the active voice, all servers combined.
pub(super) fn message_view(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    (place, online, together, voice): (Place, bool, Together, Option<Voice>),
    marks: &marks::Marks,
) -> MessageView {
    let (body, spans) = written(&message.content);
    let shown = state.shown(body, spans);
    let lang = model.lang();
    let video = note::see_video((place.0, state), message.id, voice, lang);
    let note = note::view(message, video, lang);
    let body = match &note {
        Some(note) => note.copied(),
        None => shown.text.to_string(),
    };
    let (bar, menu) = offered(model, state, message, (place, online), &body);
    let author = message.author_nickname.to_string();
    MessageView {
        id: message.id,
        author_monogram: Monogram::of(&author),
        author_color: NamedColor::of(state.roles().get(message.author_role)),
        author_photo: model.photo_key(
            state,
            (place.0, message.author_id),
            message.author_avatar.as_ref(),
        ),
        author_card: CardTarget::new(place.0, message.author_id),
        author,
        time: model.zone.format_in(message.created_at, model.lang()),
        text: text(model, message, &shown, place),
        body,
        note,
        mentions_me: notifies_me(state, message, model.notifications.prefs.replies),
        quote: replies::quote(model, state, message),
        edited: message.edited_at.is_some(),
        own: message.author_id == state.user_id(),
        bar,
        menu,
        editing: model.composer.editing() == Some(message.id),
        focused: model.thread.focused() == Some(message.id),
        reactions: reactions::message(model, state, (place.0, place.1), message.id),
        pin: super::pins::message_pin(model, state, place, message),
        attachments: super::attachments::attachments(model, (place.0, place.1), message),
        link_preview: super::link_preview::preview(model, state, message, (place, together)),
        seen: marks.seen_under(message.id),
        notices: marks.lines_under(message.id),
    }
}

/// Actions of the hover bar and of the menu (F226), "Copy text" copying
/// `body`.
fn offered(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    (place, online): (Place, bool),
    body: &str,
) -> (Vec<MessageActionView>, Option<Vec<MessageActionView>>) {
    let pin_action = match message.pin {
        PinState::Pinned => ChannelAction::Unpin,
        PinState::Unpinned => ChannelAction::Pin,
    };
    let standing = Standing {
        online,
        own: message.author_id == state.user_id(),
        writes: state.may_in(place.1, ChannelAction::Write),
        reacts: state.may_in(place.1, ChannelAction::React),
        pin: message.pin,
        pins: state.may_in(place.1, pin_action),
        deletes: state.may_on_message(message, MessageGesture::Delete),
        preview: AppModel::may_remove_preview(state, message)
            && model.shown_preview(state, message, place).is_some(),
    };
    let open = model
        .message_menu
        .is_open_on((place.0, place.1), message.id);
    actions::views(model, ((place.0, place.1), message), body, standing, open)
}

/// Text of a message ready to draw, from its document kept by the
/// model and its displayed text `shown`, computed once for the message
/// (F281). The screen parses nothing: the engine updates the documents
/// before each screen (`AppModel::sync_bodies`). A message it has not
/// seen stays empty, and the engine tests see it. A message of a kind this
/// version does not know says so (F622).
fn text(model: &AppModel, message: &ChatMessage, shown: &Shown<'_>, place: Place) -> RichText {
    if message.content == MessageContent::Unknown {
        return RichText::sentence(VersionText::UnknownMessage.text(model.lang()));
    }
    let Some(kept) = model.bodies.shown(place, message) else {
        return RichText::default();
    };
    let marks = Marks {
        server: place.0,
        message: message.id,
        mentions: &message.mentions,
        shown,
        revealed: kept.revealed,
        raw_code: kept.raw_code,
    };
    rich_text(kept.document, &marks)
}
