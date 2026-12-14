//! The "GIF" tab of the admin menu (F251, F252): rename and remove a GIF,
//! enable or disable the library. The server judges the right (admins
//! only) and the state of the library; its refusals are said in the tab.
//! Nothing is broadcast when the content changes: the list is asked
//! again once the server accepted.

use disvoice_protocol::{ClientMessage, FileRequest, GifId, GifLibraryState, GifName, RenameGif};

use crate::app::command::{Command, GifRequest, Purpose};
use crate::app::field_text::FieldText;
use crate::app::intent::AdminTab;
use crate::app::model::AppModel;
use crate::app::model::transfers::sending::request_why;
use crate::app::panels::Panel;
use crate::app::states::ServerStates;
use crate::i18n::{GifText, Translated};
use crate::servers::{RequestError, ServerId};

impl AppModel {
    /// Server of the open admin menu, on its "GIF" tab.
    pub(super) fn gif_admin_server(&self) -> Option<ServerId> {
        match self.panel.as_ref() {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::Gifs => Some(panel.server),
            Some(_) | None => None,
        }
    }

    /// "Rename" on a GIF of the list: its name goes into the field.
    pub(super) fn start_gif_rename(&mut self, gif: GifId) -> Vec<Command> {
        let name = self.files.gifs.browse.as_ref().and_then(|browse| {
            browse
                .items
                .iter()
                .find(|item| item.id == gif)
                .map(|item| item.name.to_string())
        });
        if let (Some(name), Some(Panel::Admin(panel))) = (name, self.panel.as_mut()) {
            panel.gif_rename = Some((gif, FieldText::written(&name, &mut self.revisions)));
        }
        Vec::new()
    }

    /// Leaves the renaming.
    pub(super) fn cancel_gif_rename(&mut self) {
        if let Some(Panel::Admin(panel)) = self.panel.as_mut() {
            panel.gif_rename = None;
        }
    }

    /// "Save": `rename_gif` with the name typed, if it can be a GIF's.
    pub(super) fn confirm_gif_rename(&mut self) -> Vec<Command> {
        let Some(server) = self.gif_admin_server() else {
            return Vec::new();
        };
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        let Some((gif, text)) = panel.gif_rename.as_ref() else {
            return Vec::new();
        };
        let Ok(name) = GifName::new(text.text().trim()) else {
            self.files.gifs.error = Some(Translated::new(|lang| GifText::BadName.text(lang)));
            return Vec::new();
        };
        let gif_id = gif.clone();
        panel.gif_rename = None;
        let message = ClientMessage::Files(FileRequest::RenameGif(RenameGif { gif_id, name }));
        vec![request(server, message, GifRequest::Rename)]
    }

    /// "Remove": the GIF leaves the library; messages keep it (F251).
    pub(super) fn remove_gif(&mut self, gif_id: GifId) -> Vec<Command> {
        let Some(server) = self.gif_admin_server() else {
            return Vec::new();
        };
        let message = ClientMessage::Files(FileRequest::RemoveGif { gif_id });
        vec![request(server, message, GifRequest::Remove)]
    }

    /// Enables or disables the library (F252); the state shown follows
    /// `gif_library_changed`.
    pub(super) fn set_gif_library(
        &mut self,
        state: GifLibraryState,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.gif_admin_server() else {
            return Vec::new();
        };
        if states.state(server).is_none() {
            return Vec::new();
        }
        let message = ClientMessage::Files(FileRequest::SetGifLibrary { state });
        vec![request(server, message, GifRequest::SetLibrary)]
    }

    /// Answer to a GIF request: an accepted rename or removal reloads the
    /// list of the admin menu; a refusal is said where the GIFs are shown,
    /// or in the banner.
    pub(crate) fn gif_answered(
        &mut self,
        server: ServerId,
        request: GifRequest,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        if let GifRequest::Import { batch, index } = request {
            return self.import_answered(batch, index, result);
        }
        if let GifRequest::Send { channel, reply_to } = request {
            self.files.gifs.sending = false;
            if result.is_ok() {
                self.gif_sent(server, channel, reply_to);
            }
        }
        let Err(error) = result else {
            return match request {
                GifRequest::Rename | GifRequest::Remove => self.reload_admin_gifs(),
                GifRequest::Send { .. } | GifRequest::SetLibrary | GifRequest::Import { .. } => {
                    Vec::new()
                }
            };
        };
        let why = request_why(&error);
        let text = match request {
            GifRequest::Send { .. } => GifText::SendFailed(why),
            GifRequest::Rename => GifText::RenameFailed(why),
            GifRequest::Remove => GifText::RemoveFailed(why),
            GifRequest::SetLibrary => GifText::SetFailed(why),
            GifRequest::Import { .. } => return Vec::new(),
        };
        let text = Translated::new(move |lang| text.text(lang));
        match request {
            GifRequest::Send { .. } => self.notice = Some(text),
            GifRequest::Rename | GifRequest::Remove | GifRequest::SetLibrary => {
                self.files.gifs.error = Some(text);
            }
            GifRequest::Import { .. } => {}
        }
        Vec::new()
    }
}

fn request(server: ServerId, message: ClientMessage, why: GifRequest) -> Command {
    Command::Request {
        server,
        message,
        purpose: Purpose::Gif(why),
    }
}
