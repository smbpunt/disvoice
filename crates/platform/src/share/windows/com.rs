//! COM et Media Foundation : démarrage et arrêt appariés, et fil dédié qui
//! possède des objets COM.
//!
//! Les traits de `client-core` sont `Send` : un encodeur peut être créé
//! sur un fil et utilisé sur un autre. Les objets COM ne quittent donc
//! jamais le fil qui les a créés ([`Worker`]) : ils y naissent, y servent et
//! y sont libérés, avant `MFShutdown` et `CoUninitialize` du même fil.

use std::marker::PhantomData;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_client_core::media::MediaError;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use super::exchange::{CallError, Exchange, Server, exchange};
use super::mfplat::{MediaFoundation, Mfplat};

/// Attente maximale du démarrage d'un fil (création des objets COM ; pour
/// le son, activation comprise, elle-même bornée à 5 s).
const START_WAIT: Duration = Duration::from_secs(8);

/// Attente maximale de la fin d'un fil lâché.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// Transforme une erreur du système en erreur de codec, avec ce qui a
/// échoué.
pub(super) fn failed(what: &'static str) -> impl FnOnce(windows::core::Error) -> MediaError {
    move |error| MediaError::Codec(format!("{what} : {error}"))
}

/// Appartement COM multithread du fil courant, quitté au `Drop`. Pas
/// `Send` : la garde reste sur le fil qui est entré.
pub(super) struct ComApartment(PhantomData<*const ()>);

impl ComApartment {
    /// Entre dans l'appartement multithread (MTA), qui sert aussi WinRT.
    pub(super) fn multithreaded() -> Result<Self, MediaError> {
        // SAFETY: initialisation COM du fil courant ; seul un succès
        // (S_OK ou S_FALSE) construit la garde qui appelle
        // `CoUninitialize`, une fois, sur ce même fil.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(failed("CoInitializeEx"))?;
        Ok(Self(PhantomData))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: équilibre le `CoInitializeEx` réussi de ce fil.
        unsafe { CoUninitialize() };
    }
}

/// Signal de démarrage qu'un fil rend à celui qui l'a lancé.
pub(super) type Ready = SyncSender<Result<(), MediaError>>;

/// Fil nommé dont le démarrage est attendu au plus [`START_WAIT`] et la fin
/// au plus [`STOP_WAIT`] (au `Drop`) : un fil bloqué dans un pilote est
/// laissé finir seul, avec un avertissement, plutôt que de bloquer
/// l'appelant. Celui qui le possède lui demande de s'arrêter avant de le
/// lâcher.
pub(super) struct ComThread {
    finished: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl ComThread {
    /// Lance `body` sur le fil `name` ; `body` signale son démarrage par
    /// `Ready` (erreur rendue ici) puis continue jusqu'à son arrêt.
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
                // Pilote bloqué dans un appel : rien ne peut l'interrompre.
                tracing::warn!(
                    "fil {:?} toujours occupé après 2 s : laissé finir seul",
                    thread.thread().name()
                );
            }
        }
    }
}

/// Fil qui possède un état fait d'objets COM et traite des requêtes une à
/// une. Lâcher le `Worker` arrête le fil : il libère son état, puis Media
/// Foundation et COM ; on l'attend au plus [`STOP_WAIT`].
///
/// Les requêtes sont numérotées ([`Exchange`]) : une réponse en retard est
/// jetée, et l'appel suivant attend la sienne ; le fil n'est jamais tenu
/// pour mort après un dépassement.
pub(super) struct Worker<Request, Reply> {
    exchange: Exchange<Request, Reply>,
    /// Après `exchange` : le fil est arrêté avant d'être attendu.
    _thread: ComThread,
}

impl<Request: Send + 'static, Reply: Send + 'static> Worker<Request, Reply> {
    /// Démarre le fil `name` : COM, Media Foundation, puis `init` crée
    /// l'état avec les fonctions de Media Foundation ; chaque requête passe
    /// par `handle`. Rend l'erreur de `init` (ou `Unavailable` sans Media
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

    /// Envoie une requête et attend sa réponse au plus `timeout`.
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

/// Corps du fil : les gardes sont créées d'abord, donc libérées en
/// dernier, après l'état.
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
        // Plus de requêtes : la boucle du fil se termine, puis le champ
        // `_thread` l'attend.
        self.exchange.close();
    }
}
