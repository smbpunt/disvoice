//! Test transport: records the uploads, holds them until the test lets
//! them go, and answers what the test asks.

use std::sync::{Arc, Mutex, PoisonError};

use disvoice_protocol::AvatarId;
use futures_util::future::{BoxFuture, FutureExt};
use futures_util::stream::{self, StreamExt};
use hyper::StatusCode;
use hyper::body::Bytes;
use tokio::sync::Semaphore;

use super::{Content, FileTransport, Incoming, Progress, Remote, TransferError, UploadPart};
use crate::servers::FileAccess;

/// What the next transfers answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The server refuses with this status.
    Refuse(StatusCode),
}

#[derive(Default)]
struct Script {
    answer: Option<Answer>,
    uploads: Vec<(UploadPart, u64)>,
    download: Vec<u8>,
    /// Requests made, finished or not.
    attempts: usize,
    /// Thumbnails asked for, in order.
    thumbnails: Vec<Remote>,
    /// Whole pictures and files asked for, in order.
    downloads: Vec<Remote>,
    /// Thumbnails wait for [`FakeTransport::release`] too.
    hold_thumbnails: bool,
    /// Profile pictures asked for, in order.
    photos: Vec<AvatarId>,
}

/// Transport of the tests.
#[derive(Clone)]
pub(crate) struct FakeTransport {
    script: Arc<Mutex<Script>>,
    /// One permit per upload allowed to finish.
    gate: Arc<Semaphore>,
}

impl FakeTransport {
    /// Transport whose uploads wait for [`Self::release`].
    pub(crate) fn held() -> Self {
        Self {
            script: Arc::default(),
            gate: Arc::new(Semaphore::new(0)),
        }
    }

    /// Lets `count` uploads finish.
    pub(crate) fn release(&self, count: usize) {
        self.gate.add_permits(count);
    }

    /// Answer of the transfers from now on.
    pub(crate) fn answer(&self, answer: Answer) {
        self.with(|script| script.answer = Some(answer));
    }

    /// Bytes a download receives.
    pub(crate) fn serve(&self, bytes: &[u8]) {
        self.with(|script| script.download = bytes.to_vec());
    }

    /// Uploads that went to the end: part and length.
    pub(crate) fn uploads(&self) -> Vec<(UploadPart, u64)> {
        self.with(|script| script.uploads.clone())
    }

    /// Thumbnails from now on wait for [`Self::release`], like uploads.
    pub(crate) fn hold_thumbnails(&self) {
        self.with(|script| script.hold_thumbnails = true);
    }

    /// Requests made, finished or not.
    pub(crate) fn attempts(&self) -> usize {
        self.with(|script| script.attempts)
    }

    /// Thumbnails asked for, in order.
    pub(crate) fn thumbnails(&self) -> Vec<Remote> {
        self.with(|script| script.thumbnails.clone())
    }

    /// Whole pictures and files asked for, in order.
    pub(crate) fn downloads(&self) -> Vec<Remote> {
        self.with(|script| script.downloads.clone())
    }

    /// Profile pictures asked for, in order.
    pub(crate) fn photos(&self) -> Vec<AvatarId> {
        self.with(|script| script.photos.clone())
    }

    fn with<T>(&self, f: impl FnOnce(&mut Script) -> T) -> T {
        f(&mut self.script.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn outcome(&self) -> Result<(), TransferError> {
        match self.with(|script| script.answer) {
            None => Ok(()),
            Some(Answer::Refuse(status)) => Err(TransferError::Refused(status)),
        }
    }
}

impl FileTransport for FakeTransport {
    fn upload(
        &self,
        _access: FileAccess,
        part: UploadPart,
        content: Content,
        progress: Progress,
    ) -> BoxFuture<'static, Result<(), TransferError>> {
        let this = self.clone();
        async move {
            this.with(|script| script.attempts += 1);
            progress.add(content.len() / 2);
            this.gate
                .acquire()
                .await
                .map_err(TransferError::network)?
                .forget();
            this.outcome()?;
            progress.add(content.len() - content.len() / 2);
            this.with(|script| script.uploads.push((part, content.len())));
            Ok(())
        }
        .boxed()
    }

    fn download(
        &self,
        _access: FileAccess,
        remote: Remote,
        size: u64,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        let this = self.clone();
        async move {
            let exact = remote.exact_size();
            this.with(|script| {
                script.attempts += 1;
                script.downloads.push(remote);
            });
            this.outcome()?;
            let bytes = this.with(|script| script.download.clone());
            let length = if exact { size } else { bytes.len() as u64 };
            let pieces = stream::iter([Ok(Bytes::from(bytes))]).boxed();
            Ok(Incoming { length, pieces })
        }
        .boxed()
    }

    fn thumbnail(
        &self,
        _access: FileAccess,
        remote: Remote,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        let this = self.clone();
        async move {
            let held = this.with(|script| {
                script.attempts += 1;
                script.thumbnails.push(remote.clone());
                script.hold_thumbnails
            });
            if held {
                this.gate
                    .acquire()
                    .await
                    .map_err(TransferError::network)?
                    .forget();
            }
            this.outcome()?;
            let bytes = this.with(|script| script.download.clone());
            let length = bytes.len() as u64;
            let pieces = stream::iter([Ok(Bytes::from(bytes))]).boxed();
            Ok(Incoming { length, pieces })
        }
        .boxed()
    }

    fn photo(
        &self,
        _access: FileAccess,
        avatar: AvatarId,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        let this = self.clone();
        async move {
            this.with(|script| {
                script.attempts += 1;
                script.photos.push(avatar);
            });
            this.outcome()?;
            let bytes = this.with(|script| script.download.clone());
            let length = bytes.len() as u64;
            let pieces = stream::iter([Ok(Bytes::from(bytes))]).boxed();
            Ok(Incoming { length, pieces })
        }
        .boxed()
    }
}
