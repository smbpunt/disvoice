//! The words of a notification (F345): the author as title, the place
//! (« {serveur} · #{canal} », « {serveur} · {groupe} », « {serveur} ·
//! message privé ») below, then the excerpt of F193 cut at 100 characters,
//! spoiler masked and nicknames of the moment, the first file's name for
//! a message without text; « Nouveau message » if "Hide the preview" is
//! ticked.

use disvoice_protocol::{ChannelFormatting, ChatMessage, ConversationKind};

use super::super::model::bodies::excerpts::excerpt;
use super::super::model::bodies::marked::marked;
use super::super::model::{AppModel, Slot};
use super::excerpt::{first_file, or_file, parts, shown_of};
use super::server_items;
use crate::desktop::SystemNotification;
use crate::i18n::{DirectText, Lang, NotifyLabel, NotifyText, WelcomeText};
use crate::notify::{Preview, Target};
use crate::state::shown::written;
use crate::state::{PlaceInfo, ServerState};

/// Longest preview, in characters (F345).
const PREVIEW_CHARS: usize = 100;

/// The notification of `message`, received on the server of `slot`.
pub(crate) fn of(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    message: &ChatMessage,
) -> SystemNotification {
    let lang = model.lang();
    let place = message.channel_id;
    let target = Target {
        address: slot.saved.address.to_string(),
        place,
    };
    SystemNotification {
        key: target.key(),
        title: message.author_nickname.to_string(),
        subtitle: place_line(lang, slot, state, message),
        body: match model.notifications.prefs.preview {
            Preview::Shown => preview(state, message),
            Preview::Hidden => NotifyLabel::NewMessage.text(lang).to_owned(),
        },
        group: format!("{}/{}", target.address, place.get()),
    }
}

/// The place of the message, after the server's name.
fn place_line(lang: Lang, slot: &Slot, state: &ServerState, message: &ChatMessage) -> String {
    let server = server_items::name(slot, Some(state));
    match state.place(message.channel_id) {
        Some(PlaceInfo::Channel(channel)) => {
            WelcomeText::Place(server, channel.name.to_string()).text(lang)
        }
        Some(PlaceInfo::Conversation(conversation)) => match conversation.kind() {
            ConversationKind::Group => {
                DirectText::Place(server, super::direct::name(state, conversation)).text(lang)
            }
            ConversationKind::Direct => NotifyText::DirectPlace(server).text(lang),
        },
        None => server,
    }
}

/// The excerpt of the message, as one line of plain text.
fn preview(state: &ServerState, message: &ChatMessage) -> String {
    let (body, spans) = written(&message.content);
    let formatting = state
        .place(message.channel_id)
        .map_or(ChannelFormatting::Enabled, PlaceInfo::formatting);
    let source = marked(body, spans);
    let pieces = or_file(
        parts(&excerpt(&source, formatting), &shown_of(state, message)),
        body,
        first_file(message),
    );
    let text: String = pieces.into_iter().map(|piece| piece.text).collect();
    cut(&text)
}

/// At most [`PREVIEW_CHARS`] characters, an ellipsis replacing the end
/// of a longer text.
fn cut(text: &str) -> String {
    if text.chars().count() <= PREVIEW_CHARS {
        return text.to_owned();
    }
    let kept: String = text.chars().take(PREVIEW_CHARS - 1).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::cut;

    /// F345: 100 characters at most, an ellipsis at the end of a longer
    /// text; a short one as it is.
    #[test]
    fn the_preview_is_cut_at_100_characters() {
        let long = "é".repeat(150);
        let shown = cut(&long);
        assert_eq!(shown.chars().count(), 100);
        assert!(shown.ends_with('…'));
        assert_eq!(cut("bonjour"), "bonjour");
        assert_eq!(cut(&"a".repeat(100)), "a".repeat(100));
    }
}
