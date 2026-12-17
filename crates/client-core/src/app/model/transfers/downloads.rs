//! Downloads (F243): a file of a message of the displayed channel goes to
//! the download folder (the one chosen in the settings, otherwise the
//! system's Downloads folder), with its progress, then "Downloaded".
//! The client never opens the file.

use std::collections::HashMap;
use std::path::PathBuf;

use disvoice_protocol::{Attachment, FileId};

use crate::app::command::Command;
use crate::app::model::AppModel;
use crate::app::states::ServerStates;
use crate::files::thumbnails::Place;
use crate::files::transfer::Saved;
use crate::i18n::{TransferText, TransferWhy, Translated};
use crate::servers::ServerId;

/// A file to download, for the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DownloadOrder {
    pub(crate) server: ServerId,
    pub(crate) file: FileId,
    /// Name given by the sender: made safe and free when written.
    pub(crate) name: String,
    /// Folder to write it in, never created.
    pub(crate) folder: PathBuf,
    /// Size of the attachment: exactly what may be received and written.
    pub(crate) size: u64,
    /// Under a free name, or over the path the user chose.
    pub(crate) mode: SaveMode,
}

/// How a download takes its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveMode {
    /// The received name, made safe and free: never over another file.
    FreeName,
    /// "Save as" (F242): the name the user chose in the system's dialog,
    /// an existing file replaced (the dialog asked).
    Replace,
}

/// Where a download stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DownloadState {
    /// Bytes received out of the file's size; the name received.
    Running {
        name: String,
        received: u64,
        total: u64,
    },
    /// Written under this name.
    Done(Saved),
    /// Not written (the banner said why); can be started again.
    Failed,
}

/// Downloads of this launch.
#[derive(Debug, Clone, Default)]
pub(crate) struct Downloads {
    states: HashMap<(ServerId, FileId), DownloadState>,
}

impl Downloads {
    /// State of the download of a file.
    pub(crate) fn of(&self, server: ServerId, file: FileId) -> Option<&DownloadState> {
        self.states.get(&(server, file))
    }

    /// Starts a download; `false` if this file is already downloading.
    fn start(&mut self, server: ServerId, attachment: &Attachment) -> bool {
        let state = DownloadState::Running {
            name: attachment.name.to_string(),
            received: 0,
            total: attachment.size.get(),
        };
        match self.states.insert((server, attachment.id), state) {
            Some(running @ DownloadState::Running { .. }) => {
                self.states.insert((server, attachment.id), running);
                false
            }
            Some(DownloadState::Done(_) | DownloadState::Failed) | None => true,
        }
    }

    pub(crate) fn progressed(&mut self, server: ServerId, file: FileId, bytes: u64) {
        if let Some(DownloadState::Running { received, .. }) = self.states.get_mut(&(server, file))
        {
            *received = bytes;
        }
    }

    pub(crate) fn done(&mut self, server: ServerId, file: FileId, saved: Saved) {
        self.states
            .insert((server, file), DownloadState::Done(saved));
    }

    /// The download failed; the name of its file.
    fn failed(&mut self, server: ServerId, file: FileId) -> String {
        match self.states.insert((server, file), DownloadState::Failed) {
            Some(DownloadState::Running { name, .. }) => name,
            Some(DownloadState::Done(saved)) => saved.name,
            Some(DownloadState::Failed) | None => String::new(),
        }
    }

    /// Stops a running download; `false` if it is not running.
    fn cancel(&mut self, server: ServerId, file: FileId) -> bool {
        let running = matches!(
            self.states.get(&(server, file)),
            Some(DownloadState::Running { .. })
        );
        if running {
            self.states.remove(&(server, file));
        }
        running
    }

    /// The server is forgotten.
    pub(crate) fn forget_server(&mut self, server: ServerId) {
        self.states.retain(|(at, _), _| *at != server);
    }
}

impl AppModel {
    /// "Download" on a file of a message of the displayed channel.
    pub(crate) fn download(&mut self, file: FileId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(folder) = self.download_folder() else {
            self.notice = Some(Translated::new(|lang| TransferText::NoFolder.text(lang)));
            return Vec::new();
        };
        let Some(place) = self.current() else {
            return Vec::new();
        };
        self.download_to(place, file, folder, None, states)
    }

    /// "Save as" of the viewer (F242): the picture `file` goes to the path
    /// chosen in the system's dialog, as it is (an existing file there is
    /// replaced: the dialog asked). Found in the thread the dialog was
    /// opened for (`place`), even if the viewer closed or another thread
    /// was opened meanwhile: never a file of the same number elsewhere.
    pub(crate) fn save_picture_as(
        &mut self,
        place: Place,
        file: FileId,
        path: PathBuf,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let (Some(folder), Some(name)) = (path.parent().map(PathBuf::from), name) else {
            return Vec::new();
        };
        self.download_to(place, file, folder, Some(name), states)
    }

    /// Downloads `file` of the thread `place` into `folder`: under the
    /// name received (made safe and free when written), or over `chosen`.
    fn download_to(
        &mut self,
        (server, channel): Place,
        file: FileId,
        folder: PathBuf,
        chosen: Option<String>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let found = state
            .messages(channel)
            .into_iter()
            .flat_map(|message| message.content.attachments())
            .find(|attachment| attachment.id == file)
            .cloned();
        let Some(attachment) = found else {
            return Vec::new();
        };
        if !self.files.downloads.start(server, &attachment) {
            return Vec::new();
        }
        let (name, mode) = match chosen {
            Some(name) => (name, SaveMode::Replace),
            None => (attachment.name.to_string(), SaveMode::FreeName),
        };
        vec![Command::Download(Box::new(DownloadOrder {
            server,
            file,
            name,
            folder,
            size: attachment.size.get(),
            mode,
        }))]
    }

    /// "Cancel" on a download of the displayed server (F243): stopped, its
    /// partial file removed, "Download" offered again.
    pub(crate) fn cancel_download(&mut self, file: FileId) -> Vec<Command> {
        let Some((server, _)) = self.current() else {
            return Vec::new();
        };
        if !self.files.downloads.cancel(server, file) {
            return Vec::new();
        }
        vec![Command::CancelDownload { server, file }]
    }

    /// The arrow of a downloaded file's card (F269): the file the client
    /// wrote is shown in the system's file browser. Nothing for a file
    /// not downloaded in this launch.
    pub(crate) fn reveal(&mut self, file: FileId) -> Vec<Command> {
        let Some((server, _)) = self.current() else {
            return Vec::new();
        };
        match self.files.downloads.of(server, file) {
            Some(DownloadState::Done(saved)) => vec![Command::Reveal(saved.path.clone())],
            Some(DownloadState::Running { .. } | DownloadState::Failed) | None => Vec::new(),
        }
    }

    /// The folder downloads go to: chosen, otherwise the system's.
    pub(crate) fn download_folder(&self) -> Option<PathBuf> {
        self.interface
            .download_dir
            .clone()
            .or_else(|| self.files.system_downloads.clone())
    }

    /// Download folder chosen in the settings, or back to the system's.
    pub(crate) fn set_download_folder(&mut self, folder: Option<PathBuf>) -> Vec<Command> {
        if self.interface.download_dir == folder {
            return Vec::new();
        }
        self.interface.download_dir = folder;
        vec![Command::SaveInterface(self.interface.clone())]
    }

    /// A download failed: its card can start again, the banner says why.
    pub(crate) fn download_failed(&mut self, server: ServerId, file: FileId, why: TransferWhy) {
        let name = self.files.downloads.failed(server, file);
        let text = TransferText::DownloadFailed { name, why };
        self.notice = Some(Translated::new(move |lang| text.text(lang)));
    }
}
