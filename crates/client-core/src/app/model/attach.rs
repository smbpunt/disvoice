//! Files attached to the drafts (F234, F235): one list per channel, kept
//! while the channel is hidden, like its draft. Each file is read and
//! prepared outside the interface task ([`Command::PrepareFile`]); its
//! outcome comes back through [`AppModel::file_prepared`].
//!
//! The limits checked here only spare a useless upload: the server checks
//! them again on every upload (F233).

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, MaxFileSize};

use super::AppModel;
use crate::app::command::Command;
use crate::app::intent::{Attachable, FilesIntent};
use crate::app::states::ServerStates;
use crate::files::attach::{LoadError, Loaded};
use crate::files::picture::ImageRefusal;
use crate::i18n::{FilesText, Translated};
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::draft_files::{
    AttachRefusal, DraftFile, DraftFileId, DraftFileStatus, DraftFiles, Unprepared,
};

/// Draft of a channel of a server.
pub(crate) type Place = (ServerId, ChannelId);

/// Attached files of every draft.
#[derive(Debug, Clone, Default)]
pub(crate) struct Attached {
    lists: HashMap<Place, DraftFiles>,
    next: DraftFileId,
}

impl Attached {
    /// The server is forgotten: its drafts with it.
    pub(crate) fn forget_server(&mut self, id: ServerId) {
        self.lists.retain(|(server, _), _| *server != id);
    }

    /// New identity: no draft is kept.
    pub(crate) fn clear(&mut self) {
        self.lists.clear();
    }

    /// Files attached to the draft of this channel.
    pub(crate) fn of(&self, place: Place) -> Option<&DraftFiles> {
        self.lists.get(&place)
    }

    /// Channels deleted on this server, and conversations hidden, lose
    /// their attached files; `state` is the server's new state.
    pub(crate) fn forget_deleted(&mut self, server: ServerId, state: &ServerState) {
        self.lists
            .retain(|(id, channel), _| *id != server || state.has_place(*channel));
    }

    /// Files of this draft, taken out to be sent if they are all ready;
    /// none while one is still being prepared ([`Self::preparing`]).
    pub(crate) fn take_ready(&mut self, place: Place) -> Vec<DraftFile> {
        self.lists
            .get_mut(&place)
            .and_then(DraftFiles::take_ready)
            .unwrap_or_default()
    }

    /// Does this draft have files?
    pub(crate) fn has_files(&self, place: Place) -> bool {
        self.lists
            .get(&place)
            .is_some_and(|list| !list.files().is_empty())
    }

    /// Is a file of this draft still being prepared?
    pub(crate) fn preparing(&self, place: Place) -> bool {
        self.lists.get(&place).is_some_and(|list| {
            list.files()
                .iter()
                .any(|file| matches!(file.status, DraftFileStatus::Preparing(_)))
        })
    }

    /// Files of a send that did not go through, back into their draft;
    /// how many no longer fit (5 at most).
    pub(crate) fn restore(&mut self, place: Place, files: Vec<DraftFile>) -> usize {
        self.list_mut(place).restore(files)
    }

    fn list_mut(&mut self, place: Place) -> &mut DraftFiles {
        self.lists.entry(place).or_default()
    }

    fn remove(&mut self, place: Place, id: DraftFileId) {
        if let Some(list) = self.lists.get_mut(&place) {
            list.remove(id);
        }
    }

    fn take_id(&mut self) -> DraftFileId {
        let id = self.next;
        self.next = id.next();
        id
    }
}

/// What a file is prepared for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrepareFor {
    /// The draft of `place`, where it is file `id`.
    Draft { place: Place, id: DraftFileId },
    /// File `index` of an import into the GIF library (F251).
    GifImport {
        batch: crate::app::intent::SendId,
        index: usize,
    },
}

/// File to read and prepare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrepareRequest {
    pub(crate) target: PrepareFor,
    pub(crate) source: Attachable,
    /// Server's limit at the time of the request, for the choice of the
    /// image's format.
    pub(crate) max: MaxFileSize,
}

/// Why a preparation gave no file.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PrepareFailure {
    /// Read or prepared, and refused.
    #[error(transparent)]
    Load(#[from] LoadError),
    /// The blocking task was interrupted.
    #[error("preparation interrupted: {0}")]
    Interrupted(#[from] tokio::task::JoinError),
    /// The engine is stopping.
    #[error("preparations closed: {0}")]
    Closed(#[from] tokio::sync::AcquireError),
}

impl PrepareFailure {
    pub(crate) fn unprepared(&self) -> Unprepared {
        match self {
            Self::Load(LoadError::Empty) => Unprepared::Empty,
            Self::Load(LoadError::Oversized) => Unprepared::Oversized,
            Self::Load(LoadError::Image(refusal)) => Unprepared::Image(*refusal),
            Self::Load(LoadError::Io(_)) | Self::Interrupted(_) | Self::Closed(_) => {
                Unprepared::Unreadable
            }
        }
    }
}

/// Outcome of a preparation, returned to the model.
#[derive(Debug)]
pub(crate) struct PreparedFile {
    pub(crate) target: PrepareFor,
    /// Prepared file, or why not; the system's reason is logged, never
    /// shown.
    pub(crate) outcome: Result<Loaded, PrepareFailure>,
}

impl AppModel {
    pub(super) fn files_intent(
        &mut self,
        intent: FilesIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match intent {
            FilesIntent::Attach(sources) => self.attach(sources, states),
            FilesIntent::Remove(id) => {
                if let Some(place) = self.current() {
                    self.attached.remove(place, id);
                }
                Vec::new()
            }
            FilesIntent::CancelSend(send) => self.cancel_send(send),
            FilesIntent::RemoveFromMessage(file) => {
                self.remove_from_message(file);
                Vec::new()
            }
            FilesIntent::Download(file) => self.download(file, states),
            FilesIntent::CancelDownload(file) => self.cancel_download(file),
            FilesIntent::Reveal(file) => self.reveal(file),
            FilesIntent::SetDownloadFolder(folder) => self.set_download_folder(folder),
            FilesIntent::ToggleGifAutoplay => {
                self.interface.gif_autoplay = self.interface.gif_autoplay.toggled();
                vec![Command::SaveInterface(self.interface.clone())]
            }
            FilesIntent::ToggleProfilePhotos => self.toggle_profile_photos(),
            FilesIntent::Pictures(intent) => self.picture_intent(intent, states),
        }
    }

    /// Adds the files to the draft of the displayed channel, those that may
    /// be; the last refusal is said in the banner.
    fn attach(&mut self, sources: Vec<Attachable>, states: &dyn ServerStates) -> Vec<Command> {
        let Some(place) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(place.0) else {
            return Vec::new();
        };
        let right = (state.channel_files(place.1), state.role());
        let max = state.file_limits().max_file_bytes;
        let editing = self.composer.editing().is_some();
        let mut commands = Vec::new();
        let mut refused = None;
        for source in sources {
            let id = self.attached.take_id();
            let list = self.attached.list_mut(place);
            let begun = match (editing, source.name()) {
                // Editing a message removes files, never adds one (F238).
                (true, _) => Err(AttachRefusal::WhileEditing),
                (false, None) => Err(AttachRefusal::Unreadable(source_text(&source))),
                (false, Some(name)) => list.begin(id, name, source.key(), right),
            };
            match begun {
                Ok(()) => commands.push(Command::PrepareFile(Box::new(PrepareRequest {
                    target: PrepareFor::Draft { place, id },
                    source,
                    max,
                }))),
                Err(refusal) => refused = Some(refusal),
            }
        }
        if let Some(refusal) = refused {
            self.refuse_file(&refusal);
        }
        commands
    }

    /// Channels deleted on `server` lose their attached files.
    pub(super) fn forget_deleted_files(&mut self, server: ServerId, states: &dyn ServerStates) {
        if let Some(state) = states.state(server) {
            self.attached.forget_deleted(server, state);
        }
    }

    /// A file is prepared: ready in its draft, or out of it with the
    /// reason; or a file of a GIF import goes on its way.
    pub(crate) fn file_prepared(
        &mut self,
        done: PreparedFile,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let (place, id) = match done.target {
            PrepareFor::Draft { place, id } => (place, id),
            PrepareFor::GifImport { batch, index } => {
                return self.import_prepared((batch, index), done.outcome);
            }
        };
        let limits = states
            .state(place.0)
            .map(ServerState::file_limits)
            .unwrap_or_default();
        let Some(list) = self.attached.lists.get_mut(&place) else {
            return Vec::new();
        };
        let outcome = done.outcome.map_err(|failure| failure.unprepared());
        if let Err(refusal) = list.finish(id, outcome, limits) {
            self.refuse_file(&refusal);
        }
        Vec::new()
    }

    fn refuse_file(&mut self, refusal: &AttachRefusal) {
        let text = match refusal {
            AttachRefusal::TooMany => FilesText::TooMany,
            AttachRefusal::TooLarge(max) => FilesText::TooLarge(max.get()),
            AttachRefusal::Empty => FilesText::Empty,
            AttachRefusal::Duplicate => FilesText::Duplicate,
            AttachRefusal::NotAllowed => FilesText::NotAllowed,
            AttachRefusal::WhileEditing => FilesText::WhileEditing,
            AttachRefusal::Unreadable(name) => FilesText::Unreadable(name.clone()),
            AttachRefusal::Image(name, refusal) => match refusal {
                ImageRefusal::TooManyPixels | ImageRefusal::TooHeavyToRead => {
                    FilesText::ImageTooLarge(name.clone())
                }
                ImageRefusal::Encoding | ImageRefusal::Thumbnail | ImageRefusal::Dimensions => {
                    FilesText::ImageNotPrepared(name.clone())
                }
            },
        };
        self.notice = Some(Translated::new(|lang| text.text(lang)));
    }
}

/// What names a file whose name cannot be used.
fn source_text(source: &Attachable) -> String {
    match source {
        Attachable::Path(path) => path.display().to_string(),
        Attachable::Pasted { name, .. } => name.clone(),
    }
}
