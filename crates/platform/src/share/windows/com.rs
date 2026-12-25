//! COM and Media Foundation: paired startup and shutdown, and a dedicated thread that
//! owns COM objects.
//!
//! The `client-core` traits are `Send`: an encoder can be created
//! on one thread and used on another. COM objects therefore never leave
//! the thread that created them ([`Worker`]): they are born there, serve there and
//! are freed there, before `MFShutdown` and `CoUninitialize` of the same thread.

use std::marker::PhantomData;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_client_core::media::MediaError;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use super::exchange::{CallError, Exchange, Server, exchange};
use super::mfplat::{MediaFoundation, Mfplat};

/// Maximum wait for a thread to start (creation of the COM objects; for
/// sound, activation included, itself bounded to 5 s).
const START_WAIT: Duration = Duration::from_secs(8);

/// Maximum wait for a dropped thread to end.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// Turns a system error into a codec error, with what
/// failed.
pub(crate) fn failed(what: &'static str) -> impl FnOnce(windows::core::Error) -> MediaError {
    move |error| MediaError::Codec(format!("{what} : {error}"))
}

/// Multithreaded COM apartment of the current thread, left on `Drop`. Not
/// `Send`: the guard stays on the thread that entered.
pub(crate) struct ComApartment(PhantomData<*const ()>);

impl ComApartment {
    /// Enters the multithreaded apartment (MTA), which also serves WinRT, and
    /// outlives this thread.
    pub(crate) fn multithreaded() -> Result<Self, MediaError> {
        crate::com::keep_multithreaded().map_err(failed("CoIncrementMTAUsage"))?;
        // SAFETY: COM initialisation of the current thread; only a success
        // (S_OK or S_FALSE) builds the guard that calls
        // `CoUninitialize`, once, on this same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(failed("CoInitializeEx"))?;
        Ok(Self(PhantomData))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: balances this thread's successful `CoInitializeEx`.
        unsafe { CoUninitialize() };
    }
}

/// Startup signal that a thread returns to the one that launched it.
pub(super) type Ready = SyncSender<Result<(), MediaError>>;

/// Named thread whose startup is awaited at most [`START_WAIT`] and whose end
/// at most [`STOP_WAIT`] (on `Drop`): a thread blocked in a driver is
/// left to finish alone, with a warning, rather than blocking
/// the caller. The one that owns it asks it to stop before
/// dropping it.
pub(super) struct ComThread {
    finished: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl ComThread {
    /// Launches `body` on thread `name`; `body` signals its startup through
    /// `Ready` (error returned here) then continues until its stop.
    pub(super) fn spawn(
        name: &str,
        body: impl FnOnce(&Ready) + Send + 'static,
    ) -> Result<Self, MediaError> {
        let (ready, started) = sync_channel::<Result<(), MediaError>>(1);
        let (done, finished) = sync_channel::<()>(1);
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                body(&ready);
                let _ = done.send(());
            })
            .map_err(|error| MediaError::Unavailable(format!("fil {name} : {error}")))?;
        let spawned = Self {
            finished,
            thread: Some(thread),
        };
        match started.recv_timeout(START_WAIT) {
            Ok(Ok(())) => Ok(spawned),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(MediaError::Unavailable(format!(
                "fil {name} : pas de démarrage"
            ))),
        }
    }
}

impl Drop for ComThread {
    fn drop(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        match self.finished.recv_timeout(STOP_WAIT) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                let _ = thread.join();
            }
            Err(RecvTimeoutError::Timeout) => {
                // Driver blocked in a call: nothing can interrupt it.
                tracing::warn!(
                    "thread {:?} still busy after 2 s: left to finish alone",
                    thread.thread().name()
                );
            }
        }
    }
}

/// Thread that owns a state made of COM objects and processes requests one
/// by one. Dropping the `Worker` stops the thread: it frees its state, then Media
/// Foundation and COM; it is awaited at most [`STOP_WAIT`].
///
/// Requests are numbered ([`Exchange`]): a late answer is
/// dropped, and the next call waits for its own; the thread is never held
/// for dead after a timeout.
pub(super) struct Worker<Request, Reply> {
    exchange: Exchange<Request, Reply>,
    /// After `exchange`: the thread is stopped before being awaited.
    _thread: ComThread,
}

impl<Request: Send + 'static, Reply: Send + 'static> Worker<Request, Reply> {
    /// Starts thread `name`: COM, Media Foundation, then `init` creates
    /// the state with Media Foundation functions; each request goes through
    /// `handle`. Returns the error of `init` (or `Unavailable` without Media
    /// Foundation).
    pub(super) fn spawn<State, Init, Handle>(
        name: &str,
        init: Init,
        mut handle: Handle,
    ) -> Result<Self, MediaError>
    where
        Init: FnOnce(Mfplat) -> Result<State, MediaError> + Send + 'static,
        Handle: FnMut(&mut State, Request) -> Reply + Send + 'static,
    {
        let (exchange, server) = exchange::<Request, Reply>();
        let thread = ComThread::spawn(name, move |ready| {
            run(init, &mut handle, server, ready);
        })?;
        Ok(Self {
            exchange,
            _thread: thread,
        })
    }

    /// Sends a request and waits for its answer at most `timeout`.
    pub(super) fn call(
        &mut self,
        request: Request,
        timeout: Duration,
    ) -> Result<Reply, MediaError> {
        self.exchange
            .call(request, timeout)
            .map_err(|error| match error {
                CallError::Late => MediaError::Codec("le codec n'a pas répondu à temps".into()),
                CallError::Stopped => MediaError::Codec("fil du codec arrêté".into()),
            })
    }
}

/// Thread body: the guards are created first, hence dropped
/// last, after the state.
fn run<Request, Reply, State>(
    init: impl FnOnce(Mfplat) -> Result<State, MediaError>,
    handle: &mut impl FnMut(&mut State, Request) -> Reply,
    server: Server<Request, Reply>,
    ready: &Ready,
) {
    let started = ComApartment::multithreaded().and_then(|com| {
        let media = MediaFoundation::start()?;
        let state = init(media.api())?;
        Ok((com, media, state))
    });
    let (_com, _media, mut state) = match started {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    server.serve(|request| handle(&mut state, request));
    drop(state);
}

impl<Request, Reply> Drop for Worker<Request, Reply> {
    fn drop(&mut self) {
        // No more requests: the thread's loop ends, then the `_thread`
        // field waits for it.
        self.exchange.close();
    }
}
