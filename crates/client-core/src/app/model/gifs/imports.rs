//! Import of GIFs by an admin (F251), several at once: each file is read
//! and prepared outside the engine task, asked with `begin_upload` of
//! target `gif_library` (announced as an image of format `gif` with its
//! thumbnail when it is one), sent, then brought into the library with
//! `import_gif`. Each file goes its own way: one refused (`not_a_gif`…)
//! stops none of the others. The server alone judges what a GIF is.

use std::path::PathBuf;

use disvoice_protocol::{
    ClientMessage, FileName, FileRequest, GifName, ImportGif, UploadId, UploadSpec, UploadTarget,
};

use crate::app::command::{Command, GifRequest, Purpose};
use crate::app::intent::{Attachable, SendId};
use crate::app::model::AppModel;
use crate::app::model::attach::{PrepareFailure, PrepareFor, PrepareRequest};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::sending::{UploadOrder, cancel_upload, request_why};
use crate::app::states::ServerStates;
use crate::files::attach::{Loaded, import_name};
use crate::files::picture::ImageRefusal;
use crate::i18n::{ImportUnprepared, TransferWhy};
use crate::servers::{RequestError, ServerId};
use crate::state::draft_files::Unprepared;

/// Where an imported file stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImportStage {
    /// Being read and prepared.
    Preparing,
    /// Asked and being sent.
    Uploading(Option<UploadId>),
    /// Sent whole; `import_gif` on its way.
    Importing(UploadId),
    /// In the library.
    Done,
    /// Not imported, and why.
    Failed(TransferWhy),
    /// Not prepared by the client, and why: nothing was sent.
    Unprepared(ImportUnprepared),
}

impl ImportStage {
    /// The upload begun on the server, while it is being sent.
    fn uploaded(&self) -> Option<UploadId> {
        match self {
            Self::Uploading(upload_id) => *upload_id,
            Self::Preparing
            | Self::Importing(_)
            | Self::Done
            | Self::Failed(_)
            | Self::Unprepared(_) => None,
        }
    }

    pub(crate) fn finished(&self) -> bool {
        match self {
            Self::Done | Self::Failed(_) | Self::Unprepared(_) => true,
            Self::Preparing | Self::Uploading(_) | Self::Importing(_) => false,
        }
    }
}

/// A file being imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ImportFile {
    pub(crate) name: String,
    gif_name: Option<GifName>,
    pub(crate) stage: ImportStage,
}

/// Files imported together.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Batch {
    id: SendId,
    server: ServerId,
    files: Vec<ImportFile>,
}

/// Imports of this launch.
#[derive(Debug, Clone, Default)]
pub(crate) struct Imports {
    batches: Vec<Batch>,
}

impl Imports {
    /// Every imported file, in order, for the admin menu of `server`.
    pub(crate) fn files(&self, server: ServerId) -> impl Iterator<Item = &ImportFile> {
        self.batches
            .iter()
            .filter(move |batch| batch.server == server)
            .flat_map(|batch| &batch.files)
    }

    /// Forgets the batches whose files are all finished.
    pub(crate) fn clear_finished(&mut self) {
        self.batches
            .retain(|batch| !batch.files.iter().all(|file| file.stage.finished()));
    }

    /// Does this send belong to an import?
    fn owns(&self, id: SendId) -> bool {
        self.batches.iter().any(|batch| batch.id == id)
    }

    fn file_mut(&mut self, id: SendId, index: usize) -> Option<(ServerId, &mut ImportFile)> {
        let batch = self.batches.iter_mut().find(|batch| batch.id == id)?;
        let server = batch.server;
        batch.files.get_mut(index).map(|file| (server, file))
    }

    /// Are all the files of this batch finished, one of them imported?
    fn landed(&self, id: SendId) -> bool {
        self.batches
            .iter()
            .find(|batch| batch.id == id)
            .is_some_and(|batch| {
                batch.files.iter().all(|file| file.stage.finished())
                    && batch
                        .files
                        .iter()
                        .any(|file| file.stage == ImportStage::Done)
            })
    }
}

impl AppModel {
    /// "Import GIFs…": the chosen files, each prepared then sent.
    pub(super) fn import_gifs(
        &mut self,
        paths: Vec<PathBuf>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.gif_admin_server() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let max = state.file_limits().max_file_bytes;
        let batch = self.files.outbox.reserve();
        let mut files = Vec::new();
        let mut commands = Vec::new();
        for (index, path) in paths.into_iter().enumerate() {
            let source = Attachable::Path(path);
            let name = source.name().map(|name| name.to_string());
            let name = name.unwrap_or_default();
            files.push(ImportFile {
                gif_name: import_name(&name),
                name,
                stage: ImportStage::Preparing,
            });
            commands.push(Command::PrepareFile(Box::new(PrepareRequest {
                target: PrepareFor::GifImport { batch, index },
                source,
                max,
            })));
        }
        self.files.gifs.imports.batches.push(Batch {
            id: batch,
            server,
            files,
        });
        commands
    }

    /// A file of an import is prepared: it is asked and sent, or fails.
    pub(crate) fn import_prepared(
        &mut self,
        (batch, index): (SendId, usize),
        outcome: Result<Loaded, PrepareFailure>,
    ) -> Vec<Command> {
        let Some((server, file)) = self.files.gifs.imports.file_mut(batch, index) else {
            return Vec::new();
        };
        let loaded = match outcome {
            Ok(loaded) => loaded,
            Err(failure) => {
                tracing::info!("GIF not prepared: {failure}");
                file.stage = ImportStage::Unprepared(unprepared(failure.unprepared()));
                return self.import_settled(batch);
            }
        };
        let Some(name) = FileName::new(file.name.clone()).ok() else {
            file.stage = ImportStage::Unprepared(ImportUnprepared::Unreadable);
            return self.import_settled(batch);
        };
        file.stage = ImportStage::Uploading(None);
        let content = loaded
            .preview
            .as_ref()
            .map_or(disvoice_protocol::UploadContent::File, |preview| {
                preview.content()
            });
        let order = UploadOrder {
            server,
            send: batch,
            index,
            target: UploadTarget::GifLibrary,
            spec: UploadSpec {
                name,
                size: loaded.body.size(),
                content,
            },
            content: loaded.body.content(),
            thumbnail: loaded
                .preview
                .as_ref()
                .map(|preview| preview.thumbnail.shared()),
        };
        vec![Command::Upload(Box::new(order))]
    }

    /// A step of a transfer of the GIF library (a picture of a GIF, or a
    /// file of an import); any other is handed back.
    pub(crate) fn import_transfer(
        &mut self,
        event: TransferEvent,
    ) -> Result<Vec<Command>, TransferEvent> {
        let (send, index) = match &event {
            TransferEvent::Begun { send, index, .. }
            | TransferEvent::Sent { send, index }
            | TransferEvent::UploadFailed { send, index, .. } => (*send, *index),
            TransferEvent::GifFetched { .. } | TransferEvent::GifFetchFailed { .. } => {
                return Ok(self.gif_fetched(event));
            }
            TransferEvent::Downloaded { .. }
            | TransferEvent::DownloadFailed { .. }
            | TransferEvent::Fetched { .. }
            | TransferEvent::FetchFailed { .. }
            | TransferEvent::PhotoFetched { .. }
            | TransferEvent::PhotoFetchFailed { .. }
            | TransferEvent::ThemeImage { .. } => return Err(event),
        };
        if !self.files.gifs.imports.owns(send) {
            return Err(event);
        }
        Ok(self.import_step((send, index), event))
    }

    /// File `index` of import `send` began, was sent whole, or failed.
    fn import_step(
        &mut self,
        (send, index): (SendId, usize),
        event: TransferEvent,
    ) -> Vec<Command> {
        let Some((server, file)) = self.files.gifs.imports.file_mut(send, index) else {
            return Vec::new();
        };
        let upload = file.stage.uploaded();
        let mut commands = Vec::new();
        match (event, upload) {
            (TransferEvent::Begun { upload, .. }, _) => {
                file.stage = ImportStage::Uploading(Some(upload));
                return commands;
            }
            (TransferEvent::Sent { .. }, Some(upload_id)) => match file.gif_name.clone() {
                Some(name) => {
                    file.stage = ImportStage::Importing(upload_id);
                    return vec![import_gif(server, (upload_id, name), (send, index))];
                }
                None => {
                    file.stage = ImportStage::Unprepared(ImportUnprepared::Unreadable);
                    commands.push(cancel_upload(server, upload_id));
                }
            },
            // Begun on the server: its upload is cancelled there too.
            (TransferEvent::UploadFailed { why, .. }, begun) => {
                file.stage = ImportStage::Failed(why);
                commands.extend(begun.map(|upload_id| cancel_upload(server, upload_id)));
            }
            (TransferEvent::Sent { .. }, None)
            | (
                TransferEvent::Downloaded { .. }
                | TransferEvent::DownloadFailed { .. }
                | TransferEvent::Fetched { .. }
                | TransferEvent::FetchFailed { .. }
                | TransferEvent::GifFetched { .. }
                | TransferEvent::GifFetchFailed { .. }
                | TransferEvent::PhotoFetched { .. }
                | TransferEvent::PhotoFetchFailed { .. }
                | TransferEvent::ThemeImage { .. },
                _,
            ) => return commands,
        }
        commands.extend(self.import_settled(send));
        commands
    }

    /// Answer to `import_gif`: imported, or refused (its upload, left
    /// waiting by the server, is cancelled).
    pub(super) fn import_answered(
        &mut self,
        batch: SendId,
        index: usize,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        let Some((server, file)) = self.files.gifs.imports.file_mut(batch, index) else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        match result {
            Ok(()) => file.stage = ImportStage::Done,
            Err(error) => {
                if let ImportStage::Importing(upload_id) = file.stage {
                    commands.push(cancel_upload(server, upload_id));
                }
                file.stage = ImportStage::Failed(request_why(&error));
            }
        }
        commands.extend(self.import_settled(batch));
        commands
    }

    /// Once every file of a batch is finished, one of them imported, the
    /// list of the admin menu is asked again.
    fn import_settled(&mut self, batch: SendId) -> Vec<Command> {
        if self.files.gifs.imports.landed(batch) {
            self.files.gifs.stale = true;
            self.renew_admin_gifs()
        } else {
            Vec::new()
        }
    }
}

/// Why a file was not prepared, in the words of an import.
fn unprepared(why: Unprepared) -> ImportUnprepared {
    match why {
        Unprepared::Unreadable => ImportUnprepared::Unreadable,
        Unprepared::Empty => ImportUnprepared::Empty,
        Unprepared::Oversized => ImportUnprepared::TooLarge,
        Unprepared::Image(ImageRefusal::TooManyPixels | ImageRefusal::TooHeavyToRead) => {
            ImportUnprepared::ImageTooLarge
        }
        Unprepared::Image(
            ImageRefusal::Encoding | ImageRefusal::Thumbnail | ImageRefusal::Dimensions,
        ) => ImportUnprepared::ImageNotPrepared,
    }
}

/// `import_gif` of file `index` of import `send`, sent whole.
fn import_gif(
    server: ServerId,
    (upload_id, name): (UploadId, GifName),
    (batch, index): (SendId, usize),
) -> Command {
    let request = FileRequest::ImportGif(ImportGif { upload_id, name });
    Command::Request {
        server,
        message: ClientMessage::Files(request),
        purpose: Purpose::Gif(GifRequest::Import { batch, index }),
    }
}
