//! Reading the end of the log file while their view is
//! displayed (F64, F149): the same file as "Open the file", read outside
//! the async tasks. And the debug export (F148): archive written
//! outside the async tasks.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc;

use super::Engine;
use super::execute::blocking;
use crate::app::debug_export::{self, ExportRequest, Report};
use crate::audio::{Devices, list_devices};
use crate::i18n::SettingsText;
use crate::logs::{LogTail, log_file, log_files};

impl Engine {
    /// Reads the lines added to the file since the previous read and
    /// hands them to the model.
    pub(super) async fn read_logs(&mut self) {
        let mut tail = self
            .log_tail
            .take()
            .unwrap_or_else(|| LogTail::new(log_file(&self.data_dir)));
        let read = tokio::task::spawn_blocking(move || {
            let lines = tail.read_new();
            (tail, lines)
        })
        .await;
        match read {
            Ok((tail, lines)) => {
                self.log_tail = Some(tail);
                let lang = self.model.lang();
                self.model.logs_read(
                    lines.map_err(|error| {
                        SettingsText::LogsUnreadable(error.to_string()).text(lang)
                    }),
                );
            }
            Err(error) => {
                let text = SettingsText::LogsInterrupted(error.to_string());
                self.model.logs_read(Err(text.text(self.model.lang())));
            }
        }
    }

    /// Tab closed: the reading stops; at the next opening, it
    /// restarts from the last bytes of the file (128 KiB at most).
    pub(super) fn forget_logs(&mut self) {
        if !self.model.wants_logs() {
            self.log_tail = None;
        }
    }

    /// Starts writing the debug archive (F148) in a separate
    /// task: devices enumerated just now, summary, logs from the
    /// client folder. The loop continues in the meantime; the written path,
    /// or the error, comes back through [`Exports::next`].
    pub(super) fn export_logs(&mut self, request: ExportRequest) {
        let devices = Arc::clone(self.audio.devices());
        let dir = self.data_dir.clone();
        let done = self.exports.done.clone();
        tokio::spawn(async move {
            let result = write_export(request, &devices, dir).await;
            if let Err(error) = &result {
                tracing::warn!("log export impossible: {error}");
            }
            // Engine stopped: nobody left to display it.
            let _ = done.send(result);
        });
    }
}

/// Log exports in progress: each returns its outcome through this channel,
/// read by the engine loop.
pub(super) struct Exports {
    done: mpsc::UnboundedSender<ExportResult>,
    finished: mpsc::UnboundedReceiver<ExportResult>,
}

/// Path of the written archive, or the explained error.
type ExportResult = Result<PathBuf, String>;

impl Exports {
    pub(super) fn new() -> Self {
        let (done, finished) = mpsc::unbounded_channel();
        Self { done, finished }
    }

    /// Outcome of the next finished export.
    pub(super) async fn next(&mut self) -> Option<ExportResult> {
        self.finished.recv().await
    }
}

/// Writes the archive in the chosen folder; the writing itself is a
/// blocking call, made outside the async tasks.
async fn write_export(
    request: ExportRequest,
    devices: &Arc<Devices>,
    dir: PathBuf,
) -> ExportResult {
    let devices = list_devices(devices)
        .await
        .map_err(|error| error.to_string());
    let summary = debug_export::summary(&Report {
        about: &request.about,
        devices: &devices,
        prefs: &request.prefs,
        servers: &request.servers,
    });
    let stamp = request.zone.file_stamp(chrono::Utc::now());
    let target = request.dir.join(debug_export::file_name(&stamp));
    let written = target.clone();
    blocking(move || debug_export::write_archive(&target, &log_files(&dir), &summary))
        .await
        .map(|()| written)
}
