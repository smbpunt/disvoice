//! Touche globale sous macOS (F101, F103) : `CGEventTap` en écoute seule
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
//! (250 ms), si la touche est tenue, l'état réel est relu
//! (`CGEventSource…State`, et l'autorisation) : plus enfoncée, elle est
//! relâchée. Le micro ne reste jamais ouvert.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use disvoice_client_core::{InputBinding, InputError, InputEvent, InputListener, KeyState};
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopRunResult, CFRunLoopSource, kCFRunLoopCommonModes,
    kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType, CGMouseButton, CGPreflightListenEventAccess,
    CGRequestListenEventAccess,
};

mod event;
mod target;

use event::seen;
use target::{MacTarget, Probe, Seen, decide};

/// Durée d'un tour de la boucle de l'écoute, en secondes : le délai au
/// plus pour remarquer l'arrêt ou libérer une écoute retirée.
const LOOP_TURN: f64 = 0.25;

/// Aucun code de touche appris.
const NO_CODE: u32 = u32::MAX;

/// État partagé avec le rappel de l'écoute.
struct TapContext {
    target: MacTarget,
    /// Touche où écrire ; vidée à l'arrêt, sous le verrou, pour que plus
    /// rien n'y soit écrit ensuite (contrat d'[`InputListener`]).
    key: Mutex<Option<KeyState>>,
    /// Code de la touche caractère, appris au premier appui.
    learned: AtomicU32,
    /// Port de l'écoute, pour la réactiver après une désactivation.
    port: AtomicPtr<CFMachPort>,
}

impl TapContext {
    fn handle(&self, seen: Seen) {
        if seen == Seen::Lost {
            let port = self.port.load(Ordering::Acquire);
            // SAFETY: le port vit au moins aussi longtemps que ce contexte :
            // ils sont libérés ensemble par le fil de la boucle, hors de
            // tout rappel (voir `Retired`).
            if let Some(port) = unsafe { port.as_ref() } {
                CGEvent::tap_enable(port, true);
            }
        }
        let learned = self.learned();
        let (event, now_learned) = decide(self.target, seen, learned);
        if now_learned != learned
            && let Some(code) = now_learned
        {
            self.learned.store(u32::from(code), Ordering::Relaxed);
        }
        if let Some(event) = event {
            self.write(event);
        }
    }

    fn learned(&self) -> Option<u16> {
        match self.learned.load(Ordering::Relaxed) {
            NO_CODE => None,
            code => u16::try_from(code).ok(),
        }
    }

    /// Garde-fou : la touche tenue n'est plus enfoncée (relâchement
    /// manqué) ou l'autorisation a été retirée : « relâché ».
    fn check(&self) {
        let key = self.key.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = key.as_ref()
            && key.is_down()
            && !self.still_down()
        {
            key.apply(InputEvent::Released);
        }
    }

    /// Relit l'état réel de la touche suivie.
    fn still_down(&self) -> bool {
        if self.target.needs_permission() && !CGPreflightListenEventAccess() {
            return false;
        }
        let state = CGEventSourceStateID::CombinedSessionState;
        match self.target.probe(self.learned()) {
            Probe::Keys(codes) => codes
                .iter()
                .any(|&code| CGEventSource::key_state(state, code)),
            Probe::Key(code) => CGEventSource::key_state(state, code),
            Probe::Flag(flag) => CGEventSource::flags_state(state).contains(flag),
            Probe::Button(button) => u32::try_from(button)
                .is_ok_and(|button| CGEventSource::button_state(state, CGMouseButton(button))),
            Probe::Nothing => false,
        }
    }

    fn write(&self, event: InputEvent) {
        let key = self.key.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = key.as_ref() {
            key.apply(event);
        }
    }

    /// Fin de l'écoute : « relâché », puis plus rien.
    fn release(&self) {
        let mut key = self.key.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = key.take() {
            key.apply(InputEvent::Released);
        }
    }
}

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
    if let Some(seen) = seen(kind, event_ref, context.target) {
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

impl InputListener for MacInput {
    fn watch(&mut self, binding: &InputBinding, key: KeyState) -> Result<(), InputError> {
        self.unwatch();
        let target = MacTarget::of(binding)?;
        if target.needs_permission() && !CGPreflightListenEventAccess() {
            // Ouvre la demande du système, une fois ; l'utilisateur saisit
            // de nouveau la touche après avoir accordé l'autorisation.
            CGRequestListenEventAccess();
            return Err(InputError::PermissionDenied);
        }
        let context = Arc::new(TapContext {
            target,
            key: Mutex::new(Some(key)),
            learned: AtomicU32::new(NO_CODE),
            port: AtomicPtr::new(std::ptr::null_mut()),
        });
        let user_info: *const TapContext = Arc::as_ptr(&context);
        // SAFETY: `on_event` respecte le contrat du rappel ; le contexte
        // reste à la même adresse (`Arc`) et vit au moins jusqu'à la
        // libération de l'écoute par le fil de la boucle, après le retrait
        // de la source. Sans source dans une boucle, aucun rappel n'a lieu.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                target.mask(),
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
        *self.current() = Some(Arc::clone(&context));
        self.tap = Some(Tap {
            context,
            port,
            source,
        });
        Ok(())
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
