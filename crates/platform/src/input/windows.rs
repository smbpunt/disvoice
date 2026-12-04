//! Touche globale sous Windows (F101) : Raw Input avec `RIDEV_INPUTSINK`.
//! Une fenêtre cachée, jamais affichée, reçoit une copie des saisies du
//! clavier et de la souris même quand une autre application a le focus ;
//! rien n'est avalé, le jeu au premier plan reçoit la touche. La fenêtre a
//! son propre fil et sa propre pompe de messages.
//!
//! Raw Input ne garantit pas le relâchement : un jeu lancé en
//! administrateur au premier plan ou le bureau sécurisé (Ctrl+Alt+Suppr)
//! le retiennent. Un minuteur (4 fois par seconde, sans effet si la touche
//! n'est pas tenue) relit donc l'état réel des touches tenues
//! (`GetAsyncKeyState`) et signale « relâché » si plus aucune n'est
//! enfoncée : le micro ne reste jamais ouvert.
//!
//! Le périphérique (clavier ou souris) n'est inscrit à Raw Input que
//! pendant l'écoute d'une touche, et retiré (`RIDEV_REMOVE`) ensuite : en
//! activation vocale, rien n'est lu. L'inscription vaut pour tout le
//! processus : une seule écoute à la fois (le client n'en crée qu'une, par
//! `listener()`). Elle est faite sur le fil de la fenêtre, par message.

use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

use disvoice_client_core::{InputBinding, InputError, InputEvent, InputListener, KeyState};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER,
    RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, MSG, PostMessageW, PostQuitMessage, RI_KEY_BREAK, RI_KEY_E0, RegisterClassW,
    SetTimer, SetWindowLongPtrW, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_INPUT, WM_NCDESTROY, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::w;

mod target;

use target::{Seen, WinTarget, decide, settle, side_vk};

/// Code virtuel factice de Raw Input (partie d'une séquence échappée).
const VK_FAKE: u16 = 0xFF;

/// Période de la relecture de l'état réel des touches, en millisecondes.
const CHECK_PERIOD_MS: u32 = 250;

/// Page d'usage Raw Input « pupitre générique » (clavier, souris).
const GENERIC_DESKTOP: u16 = 0x01;

/// Identifiant du minuteur de relecture.
const CHECK_TIMER: usize = 1;

/// Message au fil de la fenêtre : inscrire le périphérique (`wparam` :
/// usage Raw Input).
const WM_LISTEN: u32 = WM_APP + 1;

/// Message au fil de la fenêtre : retirer le périphérique (`wparam` :
/// usage Raw Input).
const WM_STOP: u32 = WM_APP + 2;

/// Une des touches est-elle enfoncée, hors `except` ? Lecture de l'état
/// réel du clavier et de la souris.
fn any_down(codes: &[u16], except: Option<u16>) -> bool {
    codes
        .iter()
        .filter(|&&code| Some(code) != except)
        .any(|&code| {
            // SAFETY: simple lecture de l'état d'une touche.
            let state = unsafe { GetAsyncKeyState(i32::from(code)) };
            state < 0
        })
}

/// Touche suivie, où écrire son état, et si elle est tenue.
struct Watched {
    target: WinTarget,
    key: KeyState,
    held: bool,
}

impl Watched {
    /// Saisie reçue par Raw Input.
    fn on_input(&mut self, seen: Seen) {
        let Some(event) = decide(&self.target, seen) else {
            return;
        };
        let released = match seen {
            Seen::Key { vk, .. } => Some(vk),
            Seen::Mouse { .. } => None,
        };
        let others = matches!(self.target, WinTarget::Keys(_))
            && any_down(self.target.virtual_keys(), released);
        if let Some(event) = settle(event, others) {
            self.held = event == InputEvent::Pressed;
            self.key.apply(event);
        }
    }

    /// Relecture périodique : relâchement manqué par Raw Input.
    fn check(&mut self) {
        if self.held && !any_down(self.target.virtual_keys(), None) {
            self.held = false;
            self.key.apply(InputEvent::Released);
        }
    }
}

/// État partagé entre l'écoute et la fenêtre cachée.
type Shared = Mutex<Option<Watched>>;

/// Écoute globale de la touche sous Windows.
pub(crate) struct WindowsInput {
    shared: Arc<Shared>,
    /// Fenêtre cachée, pour l'arrêter (`HWND` n'est pas `Send`).
    window: isize,
}

impl WindowsInput {
    /// Crée la fenêtre cachée et inscrit l'écoute Raw Input, dans un fil
    /// dédié qui fait tourner sa pompe de messages.
    pub(crate) fn start() -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let for_window = Arc::clone(&shared);
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::Builder::new()
            .name("disvoice-touche".to_owned())
            .spawn(move || pump(for_window, &ready_tx))?;
        let window = ready_rx
            .recv()
            .map_err(|_| std::io::Error::other("fil de l'écoute arrêté"))?
            .map_err(std::io::Error::other)?;
        Ok(Self { shared, window })
    }

    fn watched(&self) -> std::sync::MutexGuard<'_, Option<Watched>> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Message au fil de la fenêtre (inscription, retrait, fermeture).
    fn post(&self, message: u32, wparam: usize) -> bool {
        // SAFETY: fenêtre de ce processus ; poster un message est permis
        // depuis n'importe quel fil.
        unsafe {
            PostMessageW(
                Some(HWND(self.window as *mut _)),
                message,
                WPARAM(wparam),
                LPARAM(0),
            )
        }
        .is_ok()
    }
}

impl InputListener for WindowsInput {
    fn watch(&mut self, binding: &InputBinding, key: KeyState) -> Result<(), InputError> {
        self.unwatch();
        let target = WinTarget::of(binding)?;
        let usage = target.usage();
        *self.watched() = Some(Watched {
            target,
            key,
            held: false,
        });
        if !self.post(WM_LISTEN, usize::from(usage)) {
            self.unwatch();
            return Err(InputError::Unavailable);
        }
        Ok(())
    }

    fn unwatch(&mut self) {
        let Some(watched) = self.watched().take() else {
            return;
        };
        watched.key.apply(InputEvent::Released);
        self.post(WM_STOP, usize::from(watched.target.usage()));
    }
}

impl Drop for WindowsInput {
    fn drop(&mut self) {
        self.unwatch();
        // Sa fermeture arrête la pompe.
        self.post(WM_CLOSE, 0);
    }
}

/// Fil de la fenêtre cachée : création, puis pompe de messages jusqu'à la
/// fermeture.
fn pump(shared: Arc<Shared>, ready: &mpsc::Sender<Result<isize, String>>) {
    let window = match create_window(shared) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(window.0 as isize)).is_err() {
        // SAFETY: fenêtre créée par ce fil.
        let _ = unsafe { DestroyWindow(window) };
        return;
    }
    let mut message = MSG::default();
    // SAFETY: pompe de messages du fil qui possède la fenêtre.
    unsafe {
        // -1 signale une erreur : la pompe s'arrête aussi.
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn create_window(shared: Arc<Shared>) -> Result<HWND, String> {
    let class = w!("DisvoiceInput");
    // SAFETY: classe et fenêtre créées sur ce fil, qui porte la pompe ;
    // `window_proc` ne lit que l'état rangé dans la fenêtre. Si la classe
    // existe déjà, `RegisterClassW` échoue sans conséquence et la fenêtre
    // se crée avec elle.
    let window = unsafe {
        let instance = GetModuleHandleW(None).map_err(|error| error.to_string())?;
        let description = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&description);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Disvoice"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|error| error.to_string())?
    };
    let state = Box::into_raw(Box::new(shared));
    // SAFETY: la boîte est rangée dans la fenêtre et rendue par
    // `WM_NCDESTROY`, dernier message de la fenêtre.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, state as isize) };
    if let Err(error) = start_timer(window) {
        // SAFETY: fenêtre créée par ce fil ; sa destruction rend la boîte.
        let _ = unsafe { DestroyWindow(window) };
        return Err(error);
    }
    Ok(window)
}

/// Lance la relecture périodique de l'état réel des touches.
fn start_timer(window: HWND) -> Result<(), String> {
    // SAFETY: minuteur de notre fenêtre, arrêté avec elle ; `WM_TIMER`
    // arrive sur ce fil.
    match unsafe { SetTimer(Some(window), CHECK_TIMER, CHECK_PERIOD_MS, None) } {
        0 => Err("minuteur de l'écoute refusé".to_owned()),
        _ => Ok(()),
    }
}

/// Inscrit (`listen`) ou retire le clavier ou la souris de Raw Input, sur
/// le fil de la fenêtre.
fn register(window: HWND, usage: u16, listen: bool) {
    let (flags, target) = if listen {
        (RIDEV_INPUTSINK, window)
    } else {
        // Retrait : sans fenêtre cible, d'après la documentation.
        (RIDEV_REMOVE, HWND::default())
    };
    let device = RAWINPUTDEVICE {
        usUsagePage: GENERIC_DESKTOP,
        usUsage: usage,
        dwFlags: RAWINPUTDEVICE_FLAGS(flags.0),
        hwndTarget: target,
    };
    // SAFETY: descripteur complet ; l'inscription vaut pour le processus
    // (une seule écoute à la fois).
    let result =
        unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
    if let Err(error) = result {
        tracing::warn!("Raw Input (usage {usage}, écoute {listen}) : {error}");
    }
}

/// Applique `action` à la touche suivie, s'il y en a une.
fn with_watched(window: HWND, action: impl FnOnce(&mut Watched)) {
    // SAFETY: valeur rangée par `create_window`, valide jusqu'à
    // `WM_NCDESTROY` ; lue sur le fil de la fenêtre.
    let state = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Arc<Shared>;
    // SAFETY: nul avant le rangement, sinon la boîte vivante.
    if let Some(shared) = unsafe { state.as_ref() } {
        let mut watched = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(watched) = watched.as_mut() {
            action(watched);
        }
    }
}

/// Procédure de la fenêtre cachée.
extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_INPUT => {
            if let Some(seen) = read_input(lparam) {
                with_watched(window, |watched| watched.on_input(seen));
            }
        }
        WM_TIMER if wparam.0 == CHECK_TIMER => with_watched(window, Watched::check),
        WM_LISTEN | WM_STOP => {
            if let Ok(usage) = u16::try_from(wparam.0) {
                register(window, usage, message == WM_LISTEN);
            }
        }
        WM_DESTROY => {
            // SAFETY: fin de la pompe de ce fil.
            unsafe { PostQuitMessage(0) };
        }
        WM_NCDESTROY => {
            // SAFETY: dernier message de la fenêtre : la boîte rangée par
            // `create_window` est reprise une seule fois, puis effacée.
            unsafe {
                let state = SetWindowLongPtrW(window, GWLP_USERDATA, 0) as *mut Arc<Shared>;
                if !state.is_null() {
                    drop(Box::from_raw(state));
                }
            }
        }
        _ => {}
    }
    // SAFETY: traitement par défaut (libère aussi les données Raw Input).
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Lit une saisie Raw Input : touche du clavier, ou boutons de souris.
fn read_input(lparam: LPARAM) -> Option<Seen> {
    let mut raw = RAWINPUT::default();
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    // SAFETY: tampon de `size` octets ; une saisie du clavier ou de la
    // souris tient dans un `RAWINPUT` (seules les données HID sont plus
    // longues, et elles ne sont pas demandées).
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some((&mut raw as *mut RAWINPUT).cast()),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 {
        return None;
    }
    // SAFETY: union lue selon `dwType`, rempli par le système.
    unsafe {
        if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
            let keyboard = raw.data.keyboard;
            let flags = u32::from(keyboard.Flags);
            (keyboard.VKey != VK_FAKE).then_some(Seen::Key {
                vk: side_vk(keyboard.VKey, keyboard.MakeCode, flags & RI_KEY_E0 != 0),
                down: flags & RI_KEY_BREAK == 0,
            })
        } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
            let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
            (flags != 0).then_some(Seen::Mouse { flags })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
