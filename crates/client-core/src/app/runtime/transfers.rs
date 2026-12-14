//! File transfers of the engine (F237, F243), each in its own task: never
//! in the engine's. At most 4 at once per server (the server refuses a
//! fifth with `503`, and more than 10 uploads asked): the others wait in
//! line, their `begin_upload` not yet sent. Each one ends with the session
//! of its token, at once, and is never retried with it. Their outcomes come
//! back through [`Transfers::next`]; the bytes moved are read by
//! [`Transfers::moved`].

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use disvoice_protocol::{ClientMessage, FileId, FileRequest, UploadId};
use tokio::sync::{mpsc, watch};
use tokio::task::AbortHandle;

use crate::app::command::Purpose;
use crate::app::model::transfers::downloads::DownloadOrder;
use crate::app::model::transfers::outbox::SendId;
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::app::model::transfers::sending::UploadOrder;
use crate::app::model::transfers::{TransferEvent, TransferKey};
use crate::files::transfer::{FileTransport, Progress};
use crate::servers::{FileAccess, PendingUpload, RequestError, ServerId};

use super::transfer_tasks::{Reporter, UploadJob, download, fetch, upload};

/// Transfers at once per server, as the server allows.
const TRANSFERS_PER_SERVER: usize = 4;

/// A transfer waiting for its turn.
#[derive(Debug)]
pub(super) enum Order {
    Upload(UploadOrder),
    Download(DownloadOrder),
    Fetch(FetchOrder),
}

impl Order {
    fn server(&self) -> ServerId {
        match self {
            Self::Upload(order) => order.server,
            Self::Download(order) => order.server,
            Self::Fetch(order) => order.place.0,
        }
    }

    fn is_of(&self, send: SendId) -> bool {
        match self {
            Self::Upload(order) => order.send == send,
            Self::Download(_) | Self::Fetch(_) => false,
        }
    }

    /// The key of the download or fetch it is, if it is one.
    fn key(&self) -> Option<TransferKey> {
        match self {
            Self::Upload(_) => None,
            Self::Download(order) => Some(TransferKey::Download(order.server, order.file)),
            Self::Fetch(order) => Some(TransferKey::Fetch(order.place.0, order.file, order.part)),
        }
    }
}

/// A transfer running.
struct Running {
    /// Number of its task, which its outcome carries.
    task_number: u64,
    server: ServerId,
    task: AbortHandle,
    progress: Progress,
    kind: RunningKind,
}

/// How a running transfer is stopped.
enum RunningKind {
    /// An upload stops once its grant, if any, has reached the model.
    Upload { stop: watch::Sender<bool> },
    /// A download or a fetch is aborted at once.
    Download,
}

/// Transfers waiting and in progress.
pub(super) struct Transfers {
    transport: Arc<dyn FileTransport>,
    done: mpsc::UnboundedSender<(u64, TransferEvent)>,
    finished: mpsc::UnboundedReceiver<(u64, TransferEvent)>,
    /// Number of the last task started.
    started: u64,
    waiting: VecDeque<Order>,
    running: HashMap<TransferKey, Running>,
}

impl Transfers {
    pub(super) fn new(transport: Arc<dyn FileTransport>) -> Self {
        let (done, finished) = mpsc::unbounded_channel();
        Self {
            transport,
            done,
            finished,
            started: 0,
            waiting: VecDeque::new(),
            running: HashMap::new(),
        }
    }

    /// A transfer joins the line.
    pub(super) fn queue(&mut self, order: Order) {
        self.waiting.push_back(order);
    }

    /// First waiting transfer whose server has a free place, taken out of
    /// the line: to start now.
    pub(super) fn next_startable(&mut self) -> Option<Order> {
        let index = self.waiting.iter().position(|order| {
            let server = order.server();
            let busy = self
                .running
                .values()
                .filter(|running| running.server == server);
            busy.count() < TRANSFERS_PER_SERVER
        })?;
        self.waiting.remove(index)
    }

    /// Sends a file: waits for the `upload_ready` of its `begun`
    /// request, then sends the file and its thumbnail.
    pub(super) fn start_upload(
        &mut self,
        order: UploadOrder,
        begun: Result<PendingUpload, RequestError>,
        access: Option<FileAccess>,
    ) {
        let (key, server) = (TransferKey::Upload(order.send, order.index), order.server);
        let (stop, stopped) = watch::channel(false);
        let job = UploadJob {
            order,
            begun,
            access,
            progress: Progress::default(),
            stop: stopped,
        };
        let progress = job.progress.clone();
        let (transport, done) = (Arc::clone(&self.transport), self.reporter());
        let task = tokio::spawn(async move {
            let (send, index) = (job.order.send, job.order.index);
            let event = match upload(transport.as_ref(), job, &done).await {
                Ok(()) => TransferEvent::Sent { send, index },
                Err(why) => TransferEvent::UploadFailed { send, index, why },
            };
            done.send(event);
        });
        let (task, kind) = (task.abort_handle(), RunningKind::Upload { stop });
        self.keep(
            key,
            Running {
                task_number: self.started,
                server,
                task,
                progress,
                kind,
            },
        );
    }

    /// Downloads a file into its folder.
    pub(super) fn start_download(&mut self, order: DownloadOrder, access: Option<FileAccess>) {
        let (key, server) = (
            TransferKey::Download(order.server, order.file),
            order.server,
        );
        let progress = Progress::default();
        let (transport, done) = (Arc::clone(&self.transport), self.reporter());
        let counted = progress.clone();
        let task = tokio::spawn(async move {
            let file = order.file;
            let event = match download(transport.as_ref(), order, access, counted).await {
                Ok(saved) => TransferEvent::Downloaded {
                    server,
                    file,
                    saved,
                },
                Err(why) => TransferEvent::DownloadFailed { server, file, why },
            };
            done.send(event);
        });
        let (task, kind) = (task.abort_handle(), RunningKind::Download);
        self.keep(
            key,
            Running {
                task_number: self.started,
                server,
                task,
                progress,
                kind,
            },
        );
    }

    /// Fetches a picture into memory.
    pub(super) fn start_fetch(&mut self, order: FetchOrder, access: Option<FileAccess>) {
        let (place, file, part) = (order.place, order.file, order.part);
        let key = TransferKey::Fetch(place.0, file, part);
        let progress = Progress::default();
        let (transport, done) = (Arc::clone(&self.transport), self.reporter());
        let task = tokio::spawn(async move {
            let event = match fetch(transport.as_ref(), order, access).await {
                Ok(bytes) => TransferEvent::Fetched {
                    place,
                    file,
                    part,
                    bytes,
                },
                Err(why) => TransferEvent::FetchFailed {
                    place,
                    file,
                    part,
                    why,
                },
            };
            done.send(event);
        });
        let running = Running {
            task_number: self.started,
            server: place.0,
            task: task.abort_handle(),
            progress,
            kind: RunningKind::Download,
        };
        self.keep(key, running);
    }

    /// Stops the uploads of a send: those waiting leave the line, those
    /// running stop at once, except one still waiting for its grant,
    /// which reports it first (so that it is cancelled) then stops.
    pub(super) fn cancel(&mut self, send: SendId) {
        self.waiting.retain(|order| !order.is_of(send));
        for (key, running) in &self.running {
            match (key, &running.kind) {
                (TransferKey::Upload(of, _), RunningKind::Upload { stop }) if *of == send => {
                    stop.send_replace(true);
                }
                (
                    TransferKey::Upload(..) | TransferKey::Download(..) | TransferKey::Fetch(..),
                    _,
                ) => {}
            }
        }
    }

    /// Stops a download at once (its partial file removed) or takes it
    /// out of the line.
    pub(super) fn cancel_download(&mut self, server: ServerId, file: FileId) {
        self.stop_one(TransferKey::Download(server, file));
    }

    /// Stops fetching a picture, or takes it out of the line.
    pub(super) fn cancel_fetch(&mut self, server: ServerId, file: FileId, part: FetchPart) {
        self.stop_one(TransferKey::Fetch(server, file, part));
    }

    fn stop_one(&mut self, key: TransferKey) {
        self.waiting.retain(|order| order.key() != Some(key));
        if let Some(running) = self.running.remove(&key) {
            running.task.abort();
        }
    }

    /// Next outcome of a transfer. That of a task cancelled or replaced
    /// meanwhile (already sent when it was stopped) is dropped: it must
    /// not end the task now running under the same key.
    pub(super) async fn next(&mut self) -> Option<TransferEvent> {
        loop {
            let (task, event) = self.finished.recv().await?;
            if self.ended(task, &event) {
                return Some(event);
            }
        }
    }

    /// The task `task` told `event`: is it still kept? It leaves the
    /// running transfers if the event ends it. A download whose file was
    /// complete before "Cancel" reached it (its outcome already sent) is
    /// still told, unless another runs under its key: its file is on the
    /// disk, the card says so rather than offering "Download" again.
    fn ended(&mut self, task: u64, event: &TransferEvent) -> bool {
        let ended = event.key();
        let Some(key) = ended else {
            return true;
        };
        let current = self
            .running
            .get(&key)
            .is_some_and(|running| running.task_number == task);
        if current {
            self.running.remove(&key);
            return true;
        }
        let written = matches!(event, TransferEvent::Downloaded { .. });
        written && !self.running.contains_key(&key)
    }

    /// Where the next task tells its outcome.
    fn reporter(&mut self) -> Reporter {
        self.started += 1;
        Reporter {
            task: self.started,
            done: self.done.clone(),
        }
    }

    /// Are transfers running (their bars to refresh)?
    pub(super) fn active(&self) -> bool {
        !self.running.is_empty()
    }

    /// Bytes moved so far by each running transfer.
    pub(super) fn moved(&self) -> Vec<(TransferKey, u64)> {
        self.running
            .iter()
            .map(|(key, running)| (*key, running.progress.get()))
            .collect()
    }

    /// Stops every transfer (engine stopping).
    pub(super) fn stop(&mut self) {
        self.waiting.clear();
        for (_, running) in self.running.drain() {
            running.task.abort();
        }
    }

    fn keep(&mut self, key: TransferKey, running: Running) {
        if let Some(previous) = self.running.insert(key, running) {
            previous.task.abort();
        }
    }
}

impl super::Engine {
    /// A file of a send joins the line (F237).
    pub(super) fn upload(&mut self, order: UploadOrder) {
        self.transfers.queue(Order::Upload(order));
        self.start_waiting();
    }

    /// A file to download joins the line (F243).
    pub(super) fn download(&mut self, order: DownloadOrder) {
        self.transfers.queue(Order::Download(order));
        self.start_waiting();
    }

    /// A picture to fetch joins the line (F240 to F242).
    pub(super) fn fetch(&mut self, order: FetchOrder) {
        self.transfers.queue(Order::Fetch(order));
        self.start_waiting();
    }

    /// Starts the waiting transfers that have a place: an upload sends
    /// its `begin_upload` only now, and only with a live file session
    /// (otherwise it fails at once, nothing sent).
    pub(super) fn start_waiting(&mut self) {
        while let Some(order) = self.transfers.next_startable() {
            let access = self.manager.file_access(order.server());
            match order {
                Order::Upload(order) => {
                    let (server, target) = (order.server, order.target);
                    let begun = match access {
                        Some(_) => self
                            .manager
                            .begin_upload(server, target, order.spec.clone()),
                        None => Err(RequestError::NotConnected),
                    };
                    self.transfers.start_upload(order, begun, access);
                }
                Order::Download(order) => self.transfers.start_download(order, access),
                Order::Fetch(order) => self.transfers.start_fetch(order, access),
            }
        }
    }

    /// Stops the uploads of a send and cancels those the server granted.
    pub(super) fn cancel_uploads(
        &mut self,
        server: ServerId,
        send: SendId,
        uploads: Vec<UploadId>,
    ) {
        self.transfers.cancel(send);
        for upload_id in uploads {
            let message = ClientMessage::Files(FileRequest::CancelUpload { upload_id });
            self.request(server, message, Purpose::CancelUpload);
        }
    }
}
