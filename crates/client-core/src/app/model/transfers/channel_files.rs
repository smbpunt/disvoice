//! "Files: everyone / admins / nobody" of a channel (F236), set by an admin
//! from the channel's settings; the server checks the role and applies it
//! at once (`layout_changed`).

use disvoice_protocol::{ChannelId, ClientMessage, FilePolicy, FileRequest};

use crate::app::command::{Command, Purpose};
use crate::app::model::AppModel;
use crate::app::panels::Panel;
use crate::i18n::{ConnectionText, TransferText, Translated};
use crate::servers::{RequestError, ServerId};

/// Setting offered by the channel's button: the next one, in the order
/// everyone, admins, nobody.
pub(crate) fn next_policy(current: FilePolicy) -> FilePolicy {
    match current {
        FilePolicy::Everyone => FilePolicy::Admins,
        FilePolicy::Admins => FilePolicy::Nobody,
        FilePolicy::Nobody => FilePolicy::Everyone,
    }
}

/// `set_channel_files`.
pub(crate) fn request(server: ServerId, channel_id: ChannelId, files: FilePolicy) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Files(FileRequest::SetChannelFiles { channel_id, files }),
        purpose: Purpose::ChannelFiles,
    }
}

impl AppModel {
    /// The server refused the setting: said in the menu.
    pub(crate) fn channel_files_failed(&mut self, error: &RequestError) {
        let (error, zone) = (error.clone(), self.zone);
        let text = Translated::new(move |lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            TransferText::PolicyFailed(reason).text(lang)
        });
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) => panel.error = Some(text),
            Some(_) | None => self.notice = Some(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_goes_round_the_three_settings() {
        assert_eq!(next_policy(FilePolicy::Everyone), FilePolicy::Admins);
        assert_eq!(next_policy(FilePolicy::Admins), FilePolicy::Nobody);
        assert_eq!(next_policy(FilePolicy::Nobody), FilePolicy::Everyone);
    }
}
