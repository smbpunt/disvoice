//! Execution of the effects requested by the model. No waiting for a network
//! response here: requests go out, their refusals come back through a channel.
//! The files (server list, settings, identity) are read and written
//! outside the async tasks.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use super::Engine;
use super::bridge::VoiceBridge;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::library::Library;
use crate::app::server_photos::{DiskChange, disk};
use crate::i18n::{ErrorText, Lang, SavedFile, SettingsLabel, SettingsText, Translated};
use disvoice_protocol::{ChannelId, ClientMessage, HistoryAnchor};

use crate::app::command::{Command, Origin, Purpose};
use crate::audio::list_devices;
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::identity::{Identity, ImportMode};
use crate::notify::{NotificationPrefs, NotificationPrefsError};
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{PendingRequest, RequestError, ServerId, ServerManager};

impl Engine {
    /// Executes the effects in order, then those they lead to. Before
    /// each one, the manager (even just replaced) takes back my
    /// microphone/headset state, for `join_voice` and `set_self_voice` (F140),
    /// and my status of the moment, for `auth` and `set_status` (F287): no
    /// connection starts with another one.
    pub(super) async fn execute(&mut self, commands: Vec<Command>) {
        let mut queue = VecDeque::from(commands);
        loop {
            self.manager.set_self_voice(self.model.self_voice());
            self.manager
                .set_status(self.model.status_now(&self.manager));
            let Some(command) = queue.pop_front() else {
                break;
            };
            queue.extend(self.execute_one(command).await);
        }
    }

    async fn execute_one(&mut self, command: Command) -> Vec<Command> {
        match command {
            Command::Connect {
                request,
                origin,
                pin,
            } => self.connect(request, origin, pin),
            Command::Request {
                server,
                message,
                purpose,
            } => self.request(server, message, purpose),
            Command::Ask {
                server,
                message,
                asked,
            } => {
                let pending = self.manager.ask(server, message);
                self.asks.wait(server, asked, pending);
            }
            Command::FetchHistory {
                server,
                channel,
                anchor,
            } => self.fetch_history(server, channel, anchor),
            Command::Chosen { server, choice } => self.manager.chosen(server, choice),
            Command::MarkRead {
                server,
                channel,
                message,
            } => {
                // A lost marking is redone at the next message read.
                if let Err(error) = self.manager.mark_read(server, channel, message) {
                    tracing::debug!("marquage comme lu impossible : {error}");
                }
            }
            Command::Reconnect(server) => {
                let result = self.manager.reconnect(server).await;
                self.restarted(server, result);
            }
            Command::ReconnectWithPassword { server, password } => {
                let result = self.manager.reconnect_with_password(server, password).await;
                self.restarted(server, result);
            }
            Command::TrustCertificate { server, presented } => {
                let result = self.manager.trust_certificate(server, presented).await;
                self.restarted(server, result);
            }
            Command::Remove(server) => {
                self.manager.remove_server(server).await;
            }
            Command::SaveServers(list) => self.save_servers(list).await,
            Command::JoinVoice { server, channel } => {
                if let Err(error) = self.manager.join_voice(server, channel) {
                    return self.model.join_failed(server, &error, &self.manager);
                }
            }
            Command::LeaveVoice => self.manager.leave_voice(),
            Command::Cue(kind) => self.audio.cue(kind, &self.model.prefs.audio),
            Command::ListenCue(kind) => self.audio.listen(kind, &self.model.prefs.audio),
            Command::SaveAudio(prefs) => self.save_audio(*prefs).await,
            Command::SaveInterface(prefs) => self.save_interface(prefs).await,
            Command::MicTest(action) => self.audio.mic_test(action),
            Command::ListDevices => {
                let devices = list_devices(self.audio.devices()).await;
                self.model.devices_listed(devices);
            }
            Command::ExportIdentity(path) => self.export_identity(path).await,
            Command::ImportIdentity(path) => return self.import_identity(path).await,
            Command::Share(command) => return self.share_command(command).await,
            Command::ExportLogs(request) => self.export_logs(*request),
            Command::SaveVisit(prefs) => self.save_visit(prefs).await,
            Command::SaveLibrary(library) => self.save_library(*library).await,
            Command::ServerPhotoDisk(change) => self.server_photo_disk(change).await,
            Command::PrepareFile(request) => self.preparations.start(*request),
            Command::PreparePhoto { ticket, path } => self.preparations.start_photo(ticket, path),
            Command::Upload(order) => self.upload(*order),
            Command::CancelUploads {
                server,
                send,
                uploads,
            } => self.cancel_uploads(server, send, uploads),
            Command::Download(order) => self.download(*order),
            // Looks at the disk and waits for the file browser's command.
            Command::Reveal(path) => {
                drop(tokio::task::spawn_blocking(move || {
                    crate::files::reveal::show(path);
                }));
            }
            // A cancelled transfer frees its place: the next one starts.
            Command::CancelDownload { server, file } => {
                self.transfers.cancel_download(server, file);
                self.start_waiting();
            }
            Command::Fetch(order) => self.fetch(*order),
            Command::CancelFetch { server, file, part } => {
                self.transfers.cancel_fetch(server, file, part);
                self.start_waiting();
            }
            Command::FetchGif(order) => self.fetch_gif(*order),
            Command::CancelGifFetch { server, gif, part } => self.cancel_gif(server, gif, part),
            Command::Photo(change) => self.photo_order(change),
            Command::Desktop(command) => self.desktop_command(command),
            Command::Notify(command) => self.desktop.notify(command),
            Command::SaveNotifications(prefs) => self.save_notifications(prefs).await,
        }
        Vec::new()
    }

    /// Adds a server to the manager, with the fingerprint of an
    /// invitation link if there is one (F107).
    fn connect(&mut self, request: ConnectRequest, origin: Origin, pin: Option<Fingerprint>) {
        let saved = SavedServer {
            address: request.address.clone(),
            nickname: request.nickname.clone(),
        };
        let result = self.manager.add_server_pinned(request, pin);
        self.model.server_added(saved, origin, result);
    }

    /// Sends a request; its possible refusal, or its `ack` if the model
    /// awaits it, will come back to the engine.
    pub(super) fn request(&mut self, server: ServerId, message: ClientMessage, purpose: Purpose) {
        let pending = self.manager.submit(server, message);
        self.submitted(server, purpose, pending);
    }

    /// Requests a history page (F32, F214); the channel window
    /// remembers the awaited page.
    fn fetch_history(&mut self, server: ServerId, channel: ChannelId, anchor: HistoryAnchor) {
        let pending = self.manager.fetch_history(server, channel, anchor);
        self.submitted(server, Purpose::of_history(channel, anchor), pending);
    }

    /// Request sent (or refused before leaving): its response will come back
    /// to the engine if the model awaits it.
    fn submitted(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        pending: Result<PendingRequest, RequestError>,
    ) {
        match pending {
            Ok(pending) => {
                let answers = self.answers.clone();
                tokio::spawn(async move {
                    let result = pending.await;
                    if result.is_err() || purpose.wants_ack() {
                        // Engine stopped: nobody left to notify.
                        let _ = answers.send((server, purpose, result));
                    }
                });
            }
            Err(error) => {
                // Rendered the same way as a server refusal.
                let _ = self.answers.send((server, purpose, Err(error)));
            }
        }
    }

    /// Retry refused: the model takes back the real state of the connection.
    fn restarted(&mut self, server: ServerId, result: Result<(), RequestError>) {
        let Err(error) = result else {
            return;
        };
        tracing::warn!("connection retry impossible: {error}");
        if let Some(status) = self.manager.status(server).cloned() {
            self.model.status_changed(server, &status);
        }
    }

    /// Saves the list outside the async task (F05).
    async fn save_servers(&mut self, list: ServerList) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || list.save(&dir),
            |error, lang| ErrorText::ServerList(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Servers, &error);
        }
    }

    /// Saves the audio settings outside the async task.
    async fn save_audio(&mut self, prefs: AudioPrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error, lang| ErrorText::AudioPrefs(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Audio, &error);
        }
    }

    /// Saves the interface settings outside the async task
    /// (F161, F186).
    async fn save_interface(&mut self, prefs: InterfacePrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error, lang| ErrorText::InterfacePrefs(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Interface, &error);
        }
    }

    /// Saves the notification settings and levels outside the async
    /// task, in the client folder only: never sent to a server (F342).
    async fn save_notifications(&mut self, prefs: NotificationPrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error: &NotificationPrefsError, _| error.to_string(),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Notifications, &error);
        }
    }

    /// Saves the arrangement of "Your servers" outside the async
    /// task, in the client folder only (F179).
    async fn save_library(&mut self, library: Library) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || library.save(&dir),
            |error, lang| ErrorText::Library(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Library, &error);
        }
    }

    /// The last picture of a server written or erased (F363); a failure
    /// costs only the picture shown before the next connection.
    async fn server_photo_disk(&mut self, change: DiskChange) {
        let dir = self.data_dir.clone();
        let written = tokio::task::spawn_blocking(move || match change {
            DiskChange::Save(address, kept) => disk::save(&dir, &address, &kept),
            DiskChange::Forget(address) => disk::forget(&dir, &address),
        })
        .await;
        match written {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("server picture file not written: {error}"),
            Err(error) => tracing::warn!("server picture file task stopped: {error}"),
        }
    }

    /// Identity export (F03).
    async fn export_identity(&mut self, path: PathBuf) {
        let identity = Arc::clone(&self.identity);
        let target = path.clone();
        let shown = path.display().to_string();
        let outcome = translated(
            move || identity.export_to(&target),
            |error, lang| ErrorText::Identity(error).text(lang),
        )
        .await
        .map(|()| Translated::new(|lang| SettingsText::IdentityExported(shown.clone()).text(lang)))
        .map_err(|error| {
            Translated::new(|lang| {
                SettingsText::ExportFailed(error.text(lang).to_owned()).text(lang)
            })
        });
        self.model.identity_finished(outcome);
    }

    /// Identity import (F03): it replaces the current one, then all
    /// connections are redone with it.
    async fn import_identity(&mut self, path: PathBuf) -> Vec<Command> {
        let identity = match read_import(path, self.data_dir.clone()).await {
            Ok(identity) => Arc::new(identity),
            Err(error) => return self.import_failed(error),
        };
        // The fingerprints in memory, a pinning not yet written included:
        // the file read now could miss it (F132).
        let known = self.manager.known_servers();
        let (manager, voice) =
            ServerManager::new(Arc::clone(&identity), known, self.options.clone());
        self.audio.stop(&mut self.bridge).await;
        self.model.audio_stopped();
        self.bridge = VoiceBridge::new(voice);
        let previous = std::mem::replace(&mut self.manager, manager);
        // The passwords are read back once the last writes of the old
        // manager are done, before any connection of the new one.
        previous.shutdown().await;
        let dir = self.data_dir.clone();
        let passwords =
            match tokio::task::spawn_blocking(move || super::files::load_passwords(&dir)).await {
                Ok(passwords) => passwords,
                Err(error) => return self.import_failed(Translated::new(|_| error.to_string())),
            };
        self.manager.keep_passwords(passwords);
        self.identity = identity;
        let commands = self
            .model
            .identity_switched(self.identity.public_key().to_string());
        let done = Translated::new(|lang| SettingsLabel::IdentityImported.text(lang).to_owned());
        self.model.identity_finished(Ok(done));
        commands
    }

    fn import_failed(&mut self, error: Translated) -> Vec<Command> {
        let text = Translated::new(|lang| {
            SettingsText::ImportFailed(error.text(lang).to_owned()).text(lang)
        });
        self.model.identity_finished(Err(text));
        Vec::new()
    }
}

/// Call to the files outside the async tasks; the error, or
/// the interruption of the call, is returned as text.
pub(super) async fn blocking<T, E, F>(call: F) -> Result<T, String>
where
    T: Send + 'static,
    E: std::fmt::Display + Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    match tokio::task::spawn_blocking(call).await {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

/// Identity imported, outside the async tasks.
async fn read_import(path: PathBuf, dir: PathBuf) -> Result<Identity, Translated> {
    let imported = move || Identity::import(&path, &dir, ImportMode::Replace);
    translated(imported, |error, lang| {
        ErrorText::Identity(error).text(lang)
    })
    .await
}

/// Call to the files outside the async tasks; the error is explained
/// in each language by `explain`, the interruption of the call taken
/// as is.
pub(super) async fn translated<T, E, F>(
    call: F,
    explain: fn(&E, Lang) -> String,
) -> Result<T, Translated>
where
    T: Send + 'static,
    E: Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    match tokio::task::spawn_blocking(call).await {
        Ok(result) => result.map_err(|error| Translated::new(|lang| explain(&error, lang))),
        Err(error) => Err(Translated::new(|_| error.to_string())),
    }
}
