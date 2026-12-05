//! Touche de push-to-talk et raccourcis globaux sous macOS (F101, F103,
//! F145) : un seul `CGEventTap` pour toutes les lignes, en écoute seule
//! (`ListenOnly`), au niveau de la session. Le système ne fait qu'en
//! envoyer une copie : l'application au premier plan, un jeu par exemple,
//! reçoit toujours la touche.
//!
//! Un fil dédié fait tourner la boucle d'événements (`CFRunLoop`) qui
//! appelle le rappel ; [`MacInput::watch`] crée l'écoute sur le fil
//! appelant et l'ajoute à cette boucle. Le clavier demande l'autorisation
//! « Surveillance des saisies » (F103).
//!
//! Un relâchement peut manquer (saisie sécurisée, écran verrouillé,
//! autorisation retirée pendant l'appui). À chaque tour de la boucle
//! (250 ms), pour chaque ligne tenue, l'état réel est relu
//! (`CGEventSource…State`, et l'autorisation) : plus enfoncée, elle est
//! relâchée. Le micro ne reste jamais ouvert, et un raccourci dont le
//! relâchement a manqué compte de nouveau au prochain appui.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use disvoice_client_core::{InputError, InputListener, InputSink, Refusals, WatchList};
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopRunResult, CFRunLoopSource, kCFRunLoopCommonModes,
    kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType, CGPreflightListenEventAccess, CGRequestListenEventAccess,
};

mod context;
mod event;
mod layout;
mod target;

use super::keymap;
use context::{TapContext, TapEntry};
use event::seen;
use target::MacTarget;

/// Durée d'un tour de la boucle de l'écoute, en secondes : le délai au
/// plus pour remarquer l'arrêt ou libérer une écoute retirée.
const LOOP_TURN: f64 = 0.25;

/// Rappel de l'écoute, appelé par CoreGraphics sur le fil de la boucle.
///
/// # Safety
///
/// `user_info` est le `TapContext` donné à la création de l'écoute, et
/// `event` un événement valide pendant l'appel.
unsafe extern "C-unwind" fn on_event(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `user_info` pointe sur le `TapContext` de l'écoute, libéré
    // par le fil de la boucle seulement après le retrait de la source et
    // la fin du tour en cours, donc jamais pendant un rappel.
    let context = unsafe { &*user_info.cast::<TapContext>() };
    // SAFETY: événement valide pendant l'appel (contrat de CoreGraphics).
    let event_ref = unsafe { event.as_ref() };
    if let Some(seen) = seen(kind, event_ref) {
        context.handle(seen);
    }
    // Écoute seule : la valeur rendue est ignorée, l'événement poursuit
    // sa route vers l'application au premier plan.
    event.as_ptr()
}

/// Écoute en cours.
struct Tap {
    context: Arc<TapContext>,
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
}

/// Écoute retirée, libérée par le fil de la boucle entre deux tours.
struct Retired(#[allow(dead_code)] Tap);

// SAFETY: une écoute retirée n'est plus que libérée, par le fil de la
// boucle ; libérer des objets CoreFoundation depuis un autre fil que celui
// qui les a créés est permis.
unsafe impl Send for Retired {}

/// Boucle de l'écoute, transmise du fil qui la fait tourner.
struct LoopHandle(CFRetained<CFRunLoop>);

// SAFETY: les fonctions de `CFRunLoop` utilisées depuis un autre fil
// (ajout et retrait d'une source, réveil) sont sûres entre fils, d'après
// la documentation d'Apple.
unsafe impl Send for LoopHandle {}

/// Écoute en cours, vue du fil de la boucle pour le garde-fou.
type Current = Arc<Mutex<Option<Arc<TapContext>>>>;

/// Écoute globale de la touche sous macOS.
pub(crate) struct MacInput {
    run_loop: CFRetained<CFRunLoop>,
    tap: Option<Tap>,
    current: Current,
    retired: mpsc::Sender<Retired>,
    stop: Arc<AtomicBool>,
}

// SAFETY: `MacInput` n'est utilisé que par un fil à la fois (`&mut self`),
// et ses objets CoreFoundation n'y servent qu'à des appels sûrs entre fils
// (source ajoutée ou retirée de la boucle, réveil, écoute activée ou
// désactivée, port invalidé). Le contexte n'est touché que sous son verrou
// ou par atomiques.
unsafe impl Send for MacInput {}

impl MacInput {
    /// Démarre le fil de la boucle, sans encore rien écouter.
    pub(crate) fn start() -> std::io::Result<Self> {
        let (handle_tx, handle_rx) = mpsc::channel();
        let (retired, graveyard) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let current = Current::default();
        let checked = Arc::clone(&current);
        thread::Builder::new()
            .name("disvoice-touche".to_owned())
            .spawn(move || run_loop(&handle_tx, &graveyard, &checked, &stopping))?;
        let LoopHandle(run_loop) = handle_rx
            .recv()
            .map_err(|_| std::io::Error::other("boucle d'événements introuvable"))?;
        Ok(Self {
            run_loop,
            tap: None,
            current,
            retired,
            stop,
        })
    }

    fn current(&self) -> std::sync::MutexGuard<'_, Option<Arc<TapContext>>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn common_modes() -> Option<&'static objc2_core_foundation::CFRunLoopMode> {
        // SAFETY: lecture d'une constante de CoreFoundation.
        unsafe { kCFRunLoopCommonModes }
    }

    /// Crée l'écoute des lignes du contexte et l'ajoute à la boucle.
    fn create_tap(&self, context: &Arc<TapContext>) -> Result<Tap, InputError> {
        let user_info: *const TapContext = Arc::as_ptr(context);
        // SAFETY: `on_event` respecte le contrat du rappel ; le contexte
        // reste à la même adresse (`Arc`) et vit au moins jusqu'à la
        // libération de l'écoute par le fil de la boucle, après le retrait
        // de la source. Sans source dans une boucle, aucun rappel n'a lieu.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                context.mask(),
                Some(on_event),
                user_info.cast_mut().cast(),
            )
        }
        .ok_or(InputError::PermissionDenied)?;
        context
            .port
            .store(NonNull::from(&*port).as_ptr(), Ordering::Release);
        let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
            port.invalidate();
            return Err(InputError::Unavailable);
        };
        self.run_loop
            .add_source(Some(&source), Self::common_modes());
        CGEvent::tap_enable(&port, true);
        self.run_loop.wake_up();
        Ok(Tap {
            context: Arc::clone(context),
            port,
            source,
        })
    }
}

/// Fil de la boucle : sert les écoutes, libère celles qui sont retirées,
/// entre deux tours, jamais pendant un rappel, et relit l'état réel de la
/// touche tenue à chaque tour (garde-fou).
fn run_loop(
    handle: &mpsc::Sender<LoopHandle>,
    graveyard: &mpsc::Receiver<Retired>,
    watching: &Mutex<Option<Arc<TapContext>>>,
    stop: &AtomicBool,
) {
    let Some(current) = CFRunLoop::current() else {
        return;
    };
    if handle.send(LoopHandle(current)).is_err() {
        return;
    }
    while !stop.load(Ordering::Acquire) {
        // SAFETY: lecture d'une constante de CoreFoundation.
        let mode = unsafe { kCFRunLoopDefaultMode };
        let result = CFRunLoop::run_in_mode(mode, LOOP_TURN, false);
        while let Ok(retired) = graveyard.try_recv() {
            drop(retired);
        }
        let watched = watching
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(context) = watched {
            context.check();
        }
        // Sans écoute, la boucle rend la main aussitôt : attendre un tour.
        if result == CFRunLoopRunResult::Finished {
            thread::sleep(Duration::from_secs_f64(LOOP_TURN));
        }
    }
}

/// Lignes que l'écoute peut suivre, et celles refusées : touche inconnue
/// d'un Mac, ou clavier sans l'autorisation « Surveillance des saisies »
/// (F103). Dans ce dernier cas, la demande du système s'ouvre, une fois
/// par écoute ; l'utilisateur saisit de nouveau la touche ou le raccourci
/// après l'avoir accordée. Les boutons de souris restent suivis.
fn entries(list: &WatchList) -> (Vec<TapEntry>, Refusals) {
    let mut entries = Vec::new();
    let mut refusals = Refusals::new();
    let mut denied = false;
    // La disposition n'est lue que si une touche caractère est suivie.
    let layout = if keymap::entries(list)
        .any(|(_, binding, _)| matches!(keymap::target(binding), Some(keymap::Target::Char(_))))
    {
        layout::current()
    } else {
        Vec::new()
    };
    for (line, binding, modifiers) in keymap::entries(list) {
        match MacTarget::of(binding, &layout) {
            Err(error) => refusals.push((line, error)),
            Ok(target) if target.needs_permission() && !CGPreflightListenEventAccess() => {
                denied = true;
                refusals.push((line, InputError::PermissionDenied));
            }
            Ok(target) => entries.push(TapEntry::new(line, target, modifiers)),
        }
    }
    if denied {
        CGRequestListenEventAccess();
    }
    (entries, refusals)
}

impl InputListener for MacInput {
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals {
        self.unwatch();
        let (entries, mut refusals) = entries(list);
        if entries.is_empty() {
            return refusals;
        }
        let lines: Vec<_> = entries.iter().map(|entry| entry.line).collect();
        let context = Arc::new(TapContext::new(entries, sink));
        match self.create_tap(&context) {
            Ok(tap) => {
                *self.current() = Some(context);
                self.tap = Some(tap);
            }
            Err(error) => {
                // Rien n'a été écrit : l'écoute n'a jamais tourné.
                refusals.extend(lines.into_iter().map(|line| (line, error.clone())));
            }
        }
        refusals
    }

    fn unwatch(&mut self) {
        let Some(tap) = self.tap.take() else {
            return;
        };
        CGEvent::tap_enable(&tap.port, false);
        *self.current() = None;
        tap.context.release();
        self.run_loop
            .remove_source(Some(&tap.source), Self::common_modes());
        tap.port.invalidate();
        self.run_loop.wake_up();
        // Fil de la boucle arrêté : plus aucun rappel, l'écoute peut être
        // libérée ici.
        if let Err(mpsc::SendError(retired)) = self.retired.send(Retired(tap)) {
            drop(retired);
        }
    }
}

impl Drop for MacInput {
    fn drop(&mut self) {
        self.unwatch();
        self.stop.store(true, Ordering::Release);
        self.run_loop.wake_up();
    }
}

#[cfg(test)]
mod tests;
