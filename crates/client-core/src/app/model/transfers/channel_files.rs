//! "Files: everyone / admins / nobody" of a channel (F236), set by an admin
//! from the channel's settings; the server checks the role and applies it
//! at once (`layout_changed`).

use disvoice_protocol::{ChannelId, ClientMessage, FilePolicy, FileRequest};

use crate::app::command::{Command, Purpose};
use crate::app::model::AppModel;
use crate::app::panels::Panel;
use crate::i18n::{ConnectionText, TransferText, Translated};
use crate::servers::{RequestError, ServerId};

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
