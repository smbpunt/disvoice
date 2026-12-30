//! What an admin changes in the list of the library (F251, F588): a name by
//! its pencil, a GIF taken away by its trash. Nothing is broadcast when the
//! library changes: the cell is corrected in place once the server accepted,
//! and the list keeps its place. It is asked again only after an import or a
//! cut, never under a name being typed.

use disvoice_protocol::{ClientMessage, ErrorCode, FileRequest, GifId, GifName, RenameGif};

use super::{Browse, Owner};
use crate::app::arming::ArmTarget;
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::{EditTarget, Judged};
use crate::app::intent::{AdminTab, GestureIntent, Intent};
use crate::app::model::{AppModel, Slot};
use crate::i18n::{GestureLabel, GifText, Translated};
use crate::servers::{RequestError, ServerId};

impl AppModel {
    /// The list of the "GIF" tab of `server`.
    fn library_of(&self, server: ServerId) -> Option<&Browse> {
        let browse = self.files.gifs.browse.as_ref()?;
        (browse.owner == Owner::Admin && browse.server == server).then_some(browse)
    }

    /// Is this GIF on screen in the tab, not scrolled away, with nothing over
    /// it? Nothing is known of the scroll until the list was drawn. While the
    /// server is away the scroll does not count: a name typed could not be
    /// saved, it stays (F579).
    pub(in super::super) fn gif_in_front(&self, server: ServerId, gif: &GifId) -> bool {
        let near = &self.files.gifs.near;
        self.admin_tab_in_front(server, AdminTab::Gifs)
            && (near.is_empty() || near.contains(gif) || self.admin_page_waits())
            && self
                .library_of(server)
                .is_some_and(|browse| browse.items.iter().any(|item| item.id == *gif))
    }

    /// Its name, where it may be renamed or deleted now.
    pub(in super::super) fn gif_to_change(&self, server: ServerId, gif: &GifId) -> Option<String> {
        if !self.gif_in_front(server, gif) || self.admin_page_waits() {
            return None;
        }
        let items = &self.library_of(server)?.items;
        let item = items.iter().find(|item| item.id == *gif)?;
        Some(item.name.to_string())
    }

    /// The pencil or the trash of a GIF pressed: the last refusal was about
    /// another gesture.
    pub(in super::super) fn forget_gif_refusal(&mut self, intent: &Intent) {
        if let Intent::Gesture(
            GestureIntent::EditName(EditTarget::Gif(..)) | GestureIntent::Arm(ArmTarget::Gif(..)),
        ) = intent
        {
            self.files.gifs.error = None;
        }
    }

    /// Sends an acceptable name; the field waits for the answer. Nothing
    /// leaves while the server is away: the field and its text stay (F579).
    pub(in super::super) fn save_gif_name(
        &mut self,
        server: ServerId,
        gif_id: GifId,
        text: String,
    ) -> Vec<Command> {
        if !self.slot(server).is_some_and(Slot::is_online) {
            return Vec::new();
        }
        let Ok(name) = GifName::new(&text) else {
            return Vec::new();
        };
        let ticket = self.name_leaves(text);
        self.files.gifs.renames.push((ticket, name.clone()));
        let target = EditTarget::Gif(server, gif_id.clone());
        vec![Command::Request {
            server,
            message: ClientMessage::Files(FileRequest::RenameGif(RenameGif { gif_id, name })),
            purpose: Purpose::Rename(target, ticket),
        }]
    }

    /// Answer to the name number `ticket`, its field already told: accepted,
    /// the cell has it; the GIF no longer there, its cell goes.
    pub(in super::super) fn gif_name_answered(
        &mut self,
        server: ServerId,
        gif: &GifId,
        ticket: u64,
        error: Option<&RequestError>,
    ) -> Vec<Command> {
        let renames = &mut self.files.gifs.renames;
        let sent = renames.iter().position(|(number, _)| *number == ticket);
        let name = sent.map(|at| renames.remove(at).1);
        let mut commands = match (error, name) {
            (None, Some(name)) => {
                self.name_gif(server, gif, name);
                Vec::new()
            }
            (Some(error), _) if no_longer_there(error) => self.gif_gone(server, gif),
            (None, None) | (Some(_), _) => Vec::new(),
        };
        commands.extend(self.renew_admin_gifs());
        commands
    }

    fn name_gif(&mut self, server: ServerId, gif: &GifId, name: GifName) {
        let browse = self.files.gifs.browse.as_mut();
        let browse = browse.filter(|b| b.owner == Owner::Admin && b.server == server);
        let item = browse.and_then(|b| b.items.iter_mut().find(|item| item.id == *gif));
        if let Some(item) = item {
            item.name = name;
        }
    }

    /// This GIF is no longer in the library: its cell goes, and the field of
    /// its name, which says so. A list left empty asks for its next page.
    pub(super) fn gif_gone(&mut self, server: ServerId, gif: &GifId) -> Vec<Command> {
        let edit = self.gestures.edit.as_ref();
        if edit.is_some_and(|edit| edit.target == EditTarget::Gif(server, gif.clone())) {
            self.gestures.edit = None;
            self.say(|_| GestureLabel::NameGone);
        }
        if self.library_of(server).is_none() {
            return Vec::new();
        }
        let gifs = &mut self.files.gifs;
        gifs.near.retain(|near| near != gif);
        let Some(browse) = gifs.browse.as_mut() else {
            return Vec::new();
        };
        browse.items.retain(|item| item.id != *gif);
        let emptied = browse.items.is_empty();
        let mut commands = gifs.pictures.settle(gifs.browse.as_ref(), &gifs.near);
        if emptied {
            commands.extend(self.more_gifs());
        }
        commands
    }

    /// The server is back: the list kept meanwhile is out of date, and the
    /// thumbnails the cut stopped may be asked again.
    pub(in super::super) fn gifs_after_cut(&mut self, server: ServerId) {
        self.files.gifs.stale = true;
        self.files.gifs.pictures.sessions(|other| other != server);
    }

    /// The list of the tab restarts from its first page if it is out of date:
    /// at once, or when the name of a GIF is no longer being changed.
    pub(in super::super) fn renew_admin_gifs(&mut self) -> Vec<Command> {
        let naming = self.gestures.edit.as_ref();
        let naming = naming.is_some_and(|edit| matches!(edit.target, EditTarget::Gif(..)));
        if !self.files.gifs.stale || naming || self.admin_page_waits() {
            return Vec::new();
        }
        let shown = self.files.gifs.browse.as_ref();
        let shown = shown.filter(|browse| browse.owner == Owner::Admin);
        let Some((server, text)) = shown.map(|browse| (browse.server, browse.text.clone())) else {
            return Vec::new();
        };
        let mut commands = self.files.gifs.pictures.release();
        commands.extend(self.start_list(server, Owner::Admin, text));
        commands
    }
}

/// Did the server refuse because the GIF is already gone?
pub(super) fn no_longer_there(error: &RequestError) -> bool {
    matches!(error, RequestError::Rejected(ErrorCode::NotFound))
}

/// What is typed, as it would be saved.
pub(in super::super) fn gif_name(typed: &str) -> Judged {
    match GifName::new(typed.trim()) {
        Ok(name) => Ok(name.to_string()),
        Err(_) => Err(Translated::new(|lang| GifText::BadName.text(lang))),
    }
}
