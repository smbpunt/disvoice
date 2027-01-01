//! Chat, en anglais.

use disvoice_protocol::MAX_MESSAGE_CHARS;

use crate::i18n::chat::ChatText;

pub(crate) fn text(text: &ChatText) -> String {
    match text {
        ChatText::NotConnected => "Not connected: the message is waiting in the message box".into(),
        ChatText::TooLong => format!("Message too long: {MAX_MESSAGE_CHARS} characters at most"),
        ChatText::ControlChar => "Control characters are not allowed in a message".to_owned(),
        ChatText::SendFailed(reason) => format!("Message not sent: {reason}"),
        ChatText::EditFailed(reason) => format!("Cannot edit: {reason}"),
        ChatText::DeleteFailed(reason) => format!("Cannot delete: {reason}"),
        ChatText::RemovePreviewFailed(reason) => {
            format!("Cannot remove the preview: {reason}")
        }
        ChatText::HistoryFailed(reason) => format!("History unavailable: {reason}"),
        ChatText::EditedMessageDeleted => "The message being edited was deleted".into(),
        ChatText::EditPlaceholder => "Edit the message (Esc to cancel)".to_owned(),
        ChatText::WritePlaceholder(channel) => format!("Message #{channel}"),
        ChatText::NoChannel => "No channel is open to you for now.".to_owned(),
        ChatText::ReadOnlyChannel => "You cannot write in this channel.".to_owned(),
        ChatText::CannotWrite => "You cannot write here".to_owned(),
        ChatText::CannotReact => "You cannot react here".to_owned(),
        ChatText::VoiceChannelChat => "Voice channel chat".to_owned(),
        ChatText::ChatLink => "chat".to_owned(),
        ChatText::LoadOlder => "Load earlier messages".to_owned(),
        ChatText::Loading => "Loading…".to_owned(),
        ChatText::ChannelStart(channel) => format!("Start of channel {channel}"),
        ChatText::Offline => "Not connected: you can't send messages right now".to_owned(),
        ChatText::EditingHint => "Editing a message — Enter to save, Esc to cancel".to_owned(),
        ChatText::Edited => "(edited)".to_owned(),
        ChatText::LoadNewer => "Load later messages".to_owned(),
        ChatText::BackToLatest => "Back to latest messages".to_owned(),
        ChatText::JumpUnavailable => "This message is no longer available.".to_owned(),
    }
}
