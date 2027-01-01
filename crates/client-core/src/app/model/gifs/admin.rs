//! The "GIF" tab of the admin menu (F251, F252, F588): what its list
//! searches, remove a GIF, enable or disable the library. The server judges
//! the right and the state of the library; its refusals are said
//! in the tab. What changes in the list is in [`super::changes`].

use disvoice_protocol::{ClientMessage, FileRequest, GifId, GifLibraryState};

use super::changes::no_longer_there;
use super::{Lookup, Owner, lookup};

use crate::app::command::{Command, GifRequest, Purpose};
use crate::app::intent::AdminTab;
use crate::app::model::AppModel;
use crate::app::model::transfers::sending::request_why;
use crate::app::panels::Panel;
use crate::app::panels::admin::AdminPanel;
use crate::app::states::ServerStates;
use crate::i18n::{GifText, Notice, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::rights::ServerRight;

impl AppModel {
    /// Server of the open admin menu, on its "GIF" tab.
    pub(super) fn gif_admin_server(&self) -> Option<ServerId> {
        match self.panel.as_ref() {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::Gifs => Some(panel.server),
            Some(_) | None => None,
        }
    }

    /// The search the list of `panel` answers, if its tab shows one: the whole
    /// library below two letters, which the server does not search (X169). While
    /// the server is away, the list stays as it is.
    pub(super) fn admin_gifs_wanted(
        &self,
        panel: &AdminPanel,
        states: &dyn ServerStates,
    ) -> Option<String> {
        let state = states.state(panel.server)?;
        let shown = panel.tab == AdminTab::Gifs
            && state.may(ServerRight::ManageGifs)
            && state.gif_library() == GifLibraryState::Enabled;
        if !shown {
            return None;
        }
        if self.admin_page_waits() {
            let browse = self.files.gifs.browse.as_ref()?;
            let kept = browse.owner == Owner::Admin && browse.server == panel.server;
            return kept.then(|| browse.text.clone());
        }
        Some(match lookup(panel.gifs.search.text()) {
            Lookup::Search(query) => query.as_str().to_owned(),
            Lookup::MostSent | Lookup::TooShort => String::new(),
        })
    }

    /// The cross of the search: the whole library is back.
    pub(super) fn clear_gif_search(&mut self) {
        if let Some(Panel::Admin(panel)) = self.panel.as_mut() {
            panel.gifs.search.write("", &mut self.revisions);
        }
    }

    /// "Remove": the GIF leaves the library; messages keep it (F251).
    pub(super) fn remove_gif(&mut self, gif_id: GifId) -> Vec<Command> {
        let Some(server) = self.gif_admin_server() else {
            return Vec::new();
        };
        let message = ClientMessage::Files(FileRequest::RemoveGif {
            gif_id: gif_id.clone(),
        });
        vec![request(server, message, GifRequest::Remove(gif_id))]
    }

    /// Enables or disables the library (F252), for the admins; the state shown follows
    /// `gif_library_changed`.
    pub(super) fn set_gif_library(
        &mut self,
        state: GifLibraryState,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.gif_admin_server() else {
            return Vec::new();
        };
        let told = states.state(server);
        if !told.is_some_and(|told| told.may(ServerRight::Administer)) {
            return Vec::new();
        }
        let message = ClientMessage::Files(FileRequest::SetGifLibrary { state });
        vec![request(server, message, GifRequest::SetLibrary)]
    }

    /// Answer to a GIF request: a GIF removed, or already gone, leaves the
    /// list; a refusal is said in the tab, or in the banner for a send.
    pub(crate) fn gif_answered(
        &mut self,
        server: ServerId,
        request: GifRequest,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        match request {
            GifRequest::Import { batch, index } => {
                return self.import_answered(batch, index, result);
            }
            GifRequest::Send { channel, reply_to } => {
                self.files.gifs.sending = false;
                match result {
                    Ok(()) => self.gif_sent(server, channel, reply_to),
                    Err(error) => {
                        let text = GifText::SendFailed(request_why(&error));
                        self.tell(Notice::new(|_| &text));
                    }
                }
            }
            GifRequest::Remove(gif) => match result {
                Err(error) if !no_longer_there(&error) => {
                    self.gif_refused(GifText::RemoveFailed(request_why(&error)));
                }
                Ok(()) | Err(_) => return self.gif_gone(server, &gif),
            },
            GifRequest::SetLibrary => {
                if let Err(error) = result {
                    self.gif_refused(GifText::SetFailed(request_why(&error)));
                }
            }
        }
        Vec::new()
    }

    fn gif_refused(&mut self, text: GifText) {
        self.files.gifs.error = Some(Translated::new(|lang| text.text(lang)));
    }
}

fn request(server: ServerId, message: ClientMessage, why: GifRequest) -> Command {
    Command::Request {
        server,
        message,
        purpose: Purpose::Gif(why),
    }
}
