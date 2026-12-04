//! Prototype T21 (jetable, branche `proto/v1.2`) : touche globale sous
//! Windows, deux méthodes côte à côte sur la même touche, en écoute seule
//! (rien n'est avalé : le jeu au premier plan reçoit la touche) :
//! - Raw Input avec `RIDEV_INPUTSINK` (fenêtre cachée, messages `WM_INPUT`
//!   reçus même quand une autre application a le focus) ;
//! - scrutation du clavier (`GetAsyncKeyState`) dans un fil, toutes les
//!   `--poll-interval-ms` millisecondes.
//!
//! Deux modes :
//! - manuel (défaut) : on appuie soi-même `--presses` fois en comptant
//!   soi-même (par exemple 20 séries de 10), dans un jeu en plein écran, puis
//!   dans un jeu lancé en administrateur ; l'essai s'arrête quand les deux
//!   méthodes ont vu `--presses` appuis, après `--idle-stop` secondes sans
//!   appui, après `--first-press-timeout` secondes si aucun appui n'est vu
//!   depuis le départ, ou sur Ctrl+C (récapitulatif et ligne JSON écrits
//!   dans tous les cas). Windows ne date pas finement les saisies : le délai absolu
//!   n'est pas mesurable dans ce mode (seul l'écart entre les deux méthodes
//!   l'est) ;
//! - `--inject N` : l'exemple poste lui-même N appuis (`SendInput`) et
//!   mesure, pour chaque méthode, le délai entre l'envoi et la réception.
//!   Windows bloque l'injection vers une application élevée (UIPI) : ce mode
//!   ne vaut que pour un jeu non élevé.
//!
//! `--probe` affiche le code virtuel de chaque touche ou bouton appuyé, pour
//! trouver la valeur de `--key`.
//!
//! ```text
//! windows_hotkey.exe --key 0x56 --presses 200 --out t21.jsonl
//! ```

#[cfg(windows)]
#[path = "windows_shared/measure.rs"]
mod measure;

#[cfg(not(windows))]
fn main() {
    eprintln!("windows_hotkey : prototype Windows seulement.");
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use clap::{Parser, ValueEnum};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyNameTextW, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
        KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
        MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY,
    };
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
        RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageTime,
        GetMessageW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, MSG, PostMessageW,
        PostQuitMessage, RI_KEY_BREAK, RegisterClassW, SetTimer, TranslateMessage, WINDOW_EX_STYLE,
        WM_APP, WM_INPUT, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
    };
    use windows::core::{BOOL, PWSTR, w};

    use crate::measure::{self, Stats, host_ns, json_bool, json_str};

    /// Bouton de souris suivi.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum MouseButton {
        Middle,
        /// Bouton latéral « précédent » (XBUTTON1).
        X1,
        /// Bouton latéral « suivant » (XBUTTON2).
        X2,
    }

    impl MouseButton {
        fn vk(self) -> u16 {
            match self {
                MouseButton::Middle => 0x04,
                MouseButton::X1 => 0x05,
                MouseButton::X2 => 0x06,
            }
        }

        /// Drapeaux Raw Input (appui, relâchement).
        fn raw_flags(self) -> (u16, u16) {
            match self {
                MouseButton::Middle => (0x0010, 0x0020),
                MouseButton::X1 => (0x0040, 0x0080),
                MouseButton::X2 => (0x0100, 0x0200),
            }
        }
    }

    fn parse_vk(text: &str) -> Result<u16, String> {
        let t = text.trim();
        let parsed = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            Some(hex) => u16::from_str_radix(hex, 16),
            None => t.parse(),
        };
        match parsed {
            Ok(v) if (1..=0xFE).contains(&v) => Ok(v),
            _ => Err("code virtuel de 1 à 254 (décimal ou 0x..)".into()),
        }
    }

    /// Prototype T21 : touche globale, Raw Input et scrutation côte à côte.
    #[derive(Parser, Debug, Clone)]
    struct Args {
        /// Appuis attendus (l'essai s'arrête quand les deux méthodes les ont vus).
        #[arg(long, default_value_t = 200)]
        presses: u32,
        /// Durée maximale, en secondes.
        #[arg(long, default_value_t = 600)]
        duration: u64,
        /// Code virtuel de la touche suivie (ex. 0x56 = V, 0x14 = Verr. Maj).
        /// Obligatoire en mode manuel (ou `--mouse-button`) ; `--probe` donne
        /// le code d'une touche.
        #[arg(long, value_parser = parse_vk)]
        key: Option<u16>,
        /// Bouton de souris suivi au lieu d'une touche.
        #[arg(long, value_enum, conflicts_with = "key")]
        mouse_button: Option<MouseButton>,
        /// Affiche le code de chaque touche ou bouton appuyé, sans mesurer.
        #[arg(long)]
        probe: bool,
        /// Poste soi-même N appuis de `--key` (défaut F13) ou du bouton, et
        /// mesure le délai d'envoi → réception de chaque méthode.
        #[arg(long)]
        inject: Option<u32>,
        /// Délai avant la première injection (le temps d'aller dans le jeu).
        #[arg(long, default_value_t = 10)]
        inject_delay: u64,
        /// Intervalle entre deux appuis injectés, en millisecondes.
        #[arg(long, default_value_t = 80)]
        inject_interval_ms: u64,
        /// Période de scrutation de `GetAsyncKeyState`, en millisecondes.
        #[arg(long, default_value_t = 1)]
        poll_interval_ms: u64,
        /// Mode manuel : fin de l'essai après N secondes sans appui suivi.
        #[arg(long, default_value_t = 15)]
        idle_stop: u64,
        /// Mode manuel : fin de l'essai si aucun appui n'est vu dans les N
        /// premières secondes (touche mal choisie, jeu qui avale tout).
        #[arg(long, default_value_t = 120)]
        first_press_timeout: u64,
        /// Fichier où ajouter la ligne JSON.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Target {
        Key(u16),
        Mouse(MouseButton),
    }

    impl Target {
        fn vk(self) -> u16 {
            match self {
                Target::Key(vk) => vk,
                Target::Mouse(b) => b.vk(),
            }
        }

        fn label(self) -> String {
            match self {
                Target::Key(vk) => format!("touche 0x{vk:02X} ({})", key_name(vk)),
                Target::Mouse(b) => format!("bouton de souris {b:?}"),
            }
        }
    }

    // -----------------------------------------------------------------------
    // Informations sur l'application au premier plan
    // -----------------------------------------------------------------------

    fn key_name(vk: u16) -> String {
        // SAFETY: conversion d'un code virtuel ; tampon de 64 caractères.
        unsafe {
            let scan = MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC);
            let mut buf = [0u16; 64];
            let n = GetKeyNameTextW((scan << 16) as i32, &mut buf);
            if n > 0 {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                "?".into()
            }
        }
    }

    /// Application au premier plan : exe, titre, élévation (`None` si le
    /// jeton n'est pas lisible, cas d'une application élevée), plein écran.
    #[derive(Clone, Debug, Default)]
    struct Foreground {
        exe: String,
        title: String,
        elevated: Option<bool>,
        fullscreen: bool,
    }

    impl Foreground {
        fn take() -> Self {
            // SAFETY: lectures sur la fenêtre au premier plan ; le handle de
            // processus est fermé avant de rendre.
            unsafe {
                let hwnd = GetForegroundWindow();
                if hwnd.0.is_null() {
                    return Self::default();
                }
                let mut title = [0u16; 256];
                let n = GetWindowTextW(hwnd, &mut title);
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let (exe, elevated) =
                    match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        Ok(handle) => {
                            let mut buf = [0u16; 520];
                            let mut len = buf.len() as u32;
                            let exe = QueryFullProcessImageNameW(
                                handle,
                                PROCESS_NAME_WIN32,
                                PWSTR(buf.as_mut_ptr()),
                                &mut len,
                            )
                            .ok()
                            .map(|_| String::from_utf16_lossy(&buf[..len as usize]))
                            .and_then(|p| p.rsplit('\\').next().map(str::to_owned))
                            .unwrap_or_else(|| format!("pid {pid}"));
                            let elevated = measure::token_elevated(handle);
                            let _ = CloseHandle(handle);
                            (exe, elevated)
                        }
                        Err(_) => (format!("pid {pid} (processus illisible)"), None),
                    };
                let mut rect = RECT::default();
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let fullscreen = GetWindowRect(hwnd, &mut rect).is_ok()
                    && GetMonitorInfoW(
                        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                        &mut info,
                    )
                    .as_bool()
                    && rect.left <= info.rcMonitor.left
                    && rect.top <= info.rcMonitor.top
                    && rect.right >= info.rcMonitor.right
                    && rect.bottom >= info.rcMonitor.bottom;
                Self {
                    exe,
                    title: String::from_utf16_lossy(&title[..n.max(0) as usize]),
                    elevated,
                    fullscreen,
                }
            }
        }

        fn text(&self) -> String {
            format!(
                "« {} » ({}) ; élevée : {} ; plein écran : {}",
                self.title,
                self.exe,
                match self.elevated {
                    Some(true) => "oui".to_string(),
                    Some(false) => "non".to_string(),
                    None => "jeton illisible (probablement élevée)".to_string(),
                },
                if self.fullscreen { "oui" } else { "non" }
            )
        }

        fn json(&self) -> String {
            format!(
                "{{\"exe\":{},\"title\":{},\"elevated\":{},\"fullscreen\":{}}}",
                json_str(&self.exe),
                json_str(&self.title),
                json_bool(self.elevated),
                self.fullscreen
            )
        }
    }

    // -----------------------------------------------------------------------
    // État
    // -----------------------------------------------------------------------

    /// Appuis vus par une méthode (instants QPC en ns).
    #[derive(Default)]
    struct Seen {
        downs: Vec<u64>,
        ups: u64,
    }

    #[derive(Default)]
    struct PollState {
        seen: Seen,
        /// Bit 0 levé sans appui vu (appui plus court que la période ?),
        /// compté à part.
        short_presses: u64,
        /// Intervalles réels entre deux lectures (ms), échantillonnés.
        intervals: Vec<f64>,
        max_interval_ms: f64,
        reads: u64,
    }

    struct State {
        args: Args,
        target: Option<Target>,
        expected: u32,
        started: Instant,
        raw: Seen,
        raw_down: bool,
        raw_autorepeat: u64,
        /// Appuis Raw Input sans périphérique source (injectés).
        raw_injected: u64,
        raw_physical: u64,
        /// Délai grossier `GetTickCount() − GetMessageTime()` (ms).
        raw_coarse_ms: Vec<f64>,
        other_events: u64,
        poll: Arc<Mutex<PollState>>,
        inject_times: Arc<Mutex<Vec<u64>>>,
        last_press: Option<Instant>,
        front_first: Option<Foreground>,
        /// Appuis de la scrutation déjà pris en compte par la minuterie.
        poll_seen: usize,
        /// Applications au premier plan vues pendant l'essai (relevé chaque
        /// seconde), sans doublon.
        fronts: Vec<Foreground>,
        last_front_sample: Option<Instant>,
        end: Option<String>,
        stop: Arc<AtomicBool>,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    /// Message posté à la fenêtre cachée par le gestionnaire de Ctrl+C.
    const WM_QUIT_REQUEST: u32 = WM_APP + 1;

    /// Fenêtre cachée, pour le gestionnaire de Ctrl+C : il tourne sur un fil
    /// créé par le système et ne reçoit aucun contexte, d'où cet atomique
    /// global (prototype jetable ; 0 tant que la fenêtre n'existe pas).
    static QUIT_HWND: AtomicIsize = AtomicIsize::new(0);

    /// Ctrl+C ou Ctrl+Pause : demande la fin propre de l'essai
    /// (récapitulatif et ligne JSON) au lieu de tuer le processus. La
    /// fermeture de la console n'est pas couverte : Windows termine le
    /// processus dès que le gestionnaire rend la main.
    unsafe extern "system" fn on_console_ctrl(_kind: u32) -> BOOL {
        let hwnd = QUIT_HWND.load(Ordering::Acquire);
        if hwnd == 0 {
            return false.into();
        }
        // SAFETY: fenêtre créée par ce processus, vivante jusqu'à la fin de
        // `main` ; poster un message est permis depuis n'importe quel fil.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                WM_QUIT_REQUEST,
                WPARAM(0),
                LPARAM(0),
            )
        };
        posted.is_ok().into()
    }

    // -----------------------------------------------------------------------
    // Raw Input
    // -----------------------------------------------------------------------

    fn on_raw_input(lparam: LPARAM) {
        let now = host_ns();
        let mut raw = RAWINPUT::default();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        // SAFETY: tampon de `size` octets ; un événement clavier ou souris
        // tient dans un `RAWINPUT` (seules les données HID sont plus longues,
        // et elles ne sont pas demandées).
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
            return;
        }
        // SAFETY: horloge en ms du message courant et compteur système.
        let coarse = unsafe { GetTickCount().wrapping_sub(GetMessageTime() as u32) };
        let injected = raw.header.hDevice.0.is_null();
        STATE.with_borrow_mut(|state| {
            let Some(s) = state.as_mut() else { return };
            // SAFETY: union lue selon `dwType` rempli par le système.
            unsafe {
                if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                    let kb = raw.data.keyboard;
                    let down = u32::from(kb.Flags) & RI_KEY_BREAK == 0;
                    if s.args.probe {
                        if down {
                            println!(
                                "touche : code virtuel 0x{:02X} ({}) — code matériel 0x{:02X}{}",
                                kb.VKey,
                                key_name(kb.VKey),
                                kb.MakeCode,
                                if injected { " — injectée" } else { "" }
                            );
                        }
                        return;
                    }
                    handle(s, Target::Key(kb.VKey), down, now, coarse, injected);
                } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
                    let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
                    for button in [MouseButton::Middle, MouseButton::X1, MouseButton::X2] {
                        let (d, u) = button.raw_flags();
                        if flags & (d | u) == 0 {
                            continue;
                        }
                        if s.args.probe {
                            if flags & d != 0 {
                                println!(
                                    "bouton de souris : --mouse-button {}",
                                    format!("{button:?}").to_lowercase()
                                );
                            }
                            continue;
                        }
                        handle(
                            s,
                            Target::Mouse(button),
                            flags & d != 0,
                            now,
                            coarse,
                            injected,
                        );
                    }
                }
            }
        });
    }

    fn handle(s: &mut State, event: Target, down: bool, now: u64, coarse_ms: u32, injected: bool) {
        if Some(event) != s.target {
            if down {
                s.other_events += 1;
            }
            return;
        }
        if down {
            if s.raw_down {
                s.raw_autorepeat += 1;
                return;
            }
            s.raw_down = true;
            s.raw.downs.push(now);
            s.raw_coarse_ms.push(f64::from(coarse_ms));
            if injected {
                s.raw_injected += 1;
            } else {
                s.raw_physical += 1;
            }
            s.last_press = Some(Instant::now());
            if s.front_first.is_none() {
                s.front_first = Some(Foreground::take());
            }
        } else {
            s.raw_down = false;
            s.raw.ups += 1;
        }
    }

    /// Vérifie les conditions de fin (minuterie de 100 ms).
    fn on_timer() {
        STATE.with_borrow_mut(|state| {
            let Some(s) = state.as_mut() else { return };
            let elapsed = s.started.elapsed();
            if elapsed >= Duration::from_secs(s.args.duration) {
                s.end = Some("durée maximale".into());
            } else if !s.args.probe {
                let poll_downs = s.poll.lock().map(|p| p.seen.downs.len()).unwrap_or(0);
                // Un appui vu par la seule scrutation compte aussi (cas
                // possible d'un jeu élevé que Raw Input ne voit pas).
                if poll_downs > s.poll_seen {
                    s.poll_seen = poll_downs;
                    s.last_press = Some(Instant::now());
                    if s.front_first.is_none() {
                        s.front_first = Some(Foreground::take());
                    }
                }
                if s.last_front_sample
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
                {
                    s.last_front_sample = Some(Instant::now());
                    let f = Foreground::take();
                    if !s
                        .fronts
                        .iter()
                        .any(|x| x.exe == f.exe && x.title == f.title)
                    {
                        s.fronts.push(f);
                    }
                }
                let all = s.raw.downs.len() as u32 >= s.expected && poll_downs as u32 >= s.expected;
                let idle = s.args.inject.is_none()
                    && s.last_press
                        .is_some_and(|t| t.elapsed() >= Duration::from_secs(s.args.idle_stop));
                let never = s.args.inject.is_none()
                    && s.last_press.is_none()
                    && elapsed >= Duration::from_secs(s.args.first_press_timeout);
                // Injection : on attend que les envois soient finis.
                let inject_done = s.args.inject.is_some()
                    && s.stop.load(Ordering::Relaxed)
                    && s.last_press
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
                if all
                    && s.last_press
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(500))
                {
                    s.end = Some("tous les appuis vus".into());
                } else if idle {
                    s.end = Some(format!("{} s sans appui", s.args.idle_stop));
                } else if never {
                    s.end = Some(format!(
                        "aucun appui vu en {} s depuis le départ",
                        s.args.first_press_timeout
                    ));
                } else if inject_done {
                    s.end = Some("injection terminée".into());
                }
            }
            if s.end.is_some() {
                // SAFETY: termine la boucle de messages de ce fil.
                unsafe { PostQuitMessage(0) };
            }
        });
    }

    extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_INPUT => {
                on_raw_input(lparam);
                // SAFETY: traitement par défaut (libère les données Raw Input).
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_TIMER => {
                on_timer();
                LRESULT(0)
            }
            WM_QUIT_REQUEST => {
                STATE.with_borrow_mut(|state| {
                    if let Some(s) = state.as_mut()
                        && s.end.is_none()
                    {
                        s.end = Some("interrompu (Ctrl+C)".into());
                    }
                });
                // SAFETY: termine la boucle de messages de ce fil.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            // SAFETY: traitement par défaut des autres messages.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    // -----------------------------------------------------------------------
    // Scrutation et injection
    // -----------------------------------------------------------------------

    fn poll_thread(
        vk: u16,
        interval: Duration,
        poll: Arc<Mutex<PollState>>,
        stop: Arc<AtomicBool>,
    ) {
        let mut was_down = false;
        let mut last = host_ns();
        let mut local_intervals: Vec<f64> = Vec::with_capacity(4096);
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: lecture de l'état d'une touche, sans effet de bord
            // autre que la remise à zéro du bit 0 (propre à ce processus).
            let state = unsafe { GetAsyncKeyState(i32::from(vk)) } as u16;
            let now = host_ns();
            let gap = now.saturating_sub(last) as f64 / 1e6;
            last = now;
            let down = state & 0x8000 != 0;
            let mut p = match poll.lock() {
                Ok(p) => p,
                Err(_) => return,
            };
            p.reads += 1;
            p.max_interval_ms = p.max_interval_ms.max(gap);
            // Un intervalle sur 16 gardé (la série complète serait énorme).
            if p.reads.is_multiple_of(16) {
                local_intervals.push(gap);
                if local_intervals.len() >= 4096 {
                    p.intervals.append(&mut local_intervals);
                }
            }
            if down && !was_down {
                p.seen.downs.push(now);
            } else if !down && was_down {
                p.seen.ups += 1;
            } else if !down && !was_down && state & 1 != 0 {
                // Appui et relâchement entre deux lectures, signalé par le
                // bit 0 (peu fiable selon Microsoft) : compté à part, pas
                // dans les appuis vus.
                p.short_presses += 1;
            }
            drop(p);
            was_down = down;
            std::thread::sleep(interval);
        }
        if let Ok(mut p) = poll.lock() {
            p.intervals.append(&mut local_intervals);
        }
    }

    fn send(inputs: &[INPUT]) -> bool {
        // SAFETY: tableau d'INPUT complet, taille de structure exacte.
        unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) == inputs.len() as u32 }
    }

    fn key_input(vk: u16, up: bool) -> INPUT {
        // SAFETY: conversion d'un code virtuel en code matériel.
        let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn mouse_input(button: MouseButton, up: bool) -> INPUT {
        let (flags, data) = match (button, up) {
            (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEUP, 0),
            (MouseButton::X1, false) => (MOUSEEVENTF_XDOWN, 1),
            (MouseButton::X1, true) => (MOUSEEVENTF_XUP, 1),
            (MouseButton::X2, false) => (MOUSEEVENTF_XDOWN, 2),
            (MouseButton::X2, true) => (MOUSEEVENTF_XUP, 2),
        };
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn inject_thread(
        target: Target,
        args: Args,
        times: Arc<Mutex<Vec<u64>>>,
        failed: Arc<Mutex<u64>>,
        stop: Arc<AtomicBool>,
    ) {
        let count = args.inject.unwrap_or(0);
        eprintln!(
            "injection de {count} appuis dans {} s : passez dans le jeu.",
            args.inject_delay
        );
        std::thread::sleep(Duration::from_secs(args.inject_delay));
        let make = |up| match target {
            Target::Key(vk) => key_input(vk, up),
            Target::Mouse(b) => mouse_input(b, up),
        };
        for _ in 0..count {
            let t = host_ns();
            if send(&[make(false)]) {
                if let Ok(mut v) = times.lock() {
                    v.push(t);
                }
            } else if let Ok(mut f) = failed.lock() {
                *f += 1;
            }
            std::thread::sleep(Duration::from_millis(30));
            let _ = send(&[make(true)]);
            std::thread::sleep(Duration::from_millis(
                args.inject_interval_ms.saturating_sub(30).max(10),
            ));
        }
        stop.store(true, Ordering::Relaxed);
    }

    // -----------------------------------------------------------------------
    // Programme
    // -----------------------------------------------------------------------

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        let target = match (args.key, args.mouse_button) {
            (_, Some(b)) => Some(Target::Mouse(b)),
            (Some(vk), None) => Some(Target::Key(vk)),
            (None, None) if args.inject.is_some() => Some(Target::Key(0x7C)), // F13
            (None, None) if args.probe => None,
            (None, None) => anyhow::bail!(
                "--key <code virtuel> ou --mouse-button obligatoire (lancer d'abord --probe pour trouver le code)"
            ),
        };
        let elevated = measure::is_elevated();
        if elevated == Some(true) {
            eprintln!(
                "ATTENTION : cet exemple tourne en administrateur ; l'essai demandé est avec Disvoice NON élevé."
            );
        }
        let expected = args.inject.unwrap_or(args.presses);

        // Fenêtre cachée (jamais affichée) destinataire de WM_INPUT.
        // SAFETY: classe et fenêtre créées sur ce fil, qui porte la boucle
        // de messages ; `wndproc` ne touche que l'état de ce fil.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: w!("DisvoiceT21Hotkey"),
                ..Default::default()
            };
            anyhow::ensure!(RegisterClassW(&class) != 0, "RegisterClassW");
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("DisvoiceT21Hotkey"),
                w!("Disvoice T21 hotkey"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x06, // clavier
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
            RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x02, // souris
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
        ];
        QUIT_HWND.store(hwnd.0 as isize, Ordering::Release);
        // SAFETY: gestionnaire `extern "system"` qui ne lit qu'un atomique et
        // poste un message.
        if let Err(e) = unsafe { SetConsoleCtrlHandler(Some(on_console_ctrl), true) } {
            eprintln!("SetConsoleCtrlHandler a échoué ({e}) : Ctrl+C tuera sans récapitulatif.");
        }
        // SAFETY: tableau de deux descripteurs complets visant notre fenêtre.
        let registered = unsafe {
            RegisterRawInputDevices(&devices, std::mem::size_of::<RAWINPUTDEVICE>() as u32)
        };
        let raw_ok = registered.is_ok();
        if let Err(e) = &registered {
            eprintln!("RegisterRawInputDevices a échoué ({e}) : Raw Input non mesuré.");
        }

        let poll = Arc::new(Mutex::new(PollState::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let inject_stop = Arc::new(AtomicBool::new(false));
        let inject_times = Arc::new(Mutex::new(Vec::new()));
        let inject_failed = Arc::new(Mutex::new(0u64));
        let poll_thread_handle = match target {
            Some(t) if !args.probe => {
                let (poll, stop) = (poll.clone(), stop.clone());
                let interval = Duration::from_millis(args.poll_interval_ms.max(1));
                Some(
                    std::thread::Builder::new()
                        .name("scrutation".into())
                        .spawn(move || {
                            poll_thread(t.vk(), interval, poll, stop);
                        })?,
                )
            }
            _ => None,
        };
        if let (Some(t), Some(_)) = (target, args.inject) {
            let (args, times, failed, stop) = (
                args.clone(),
                inject_times.clone(),
                inject_failed.clone(),
                inject_stop.clone(),
            );
            std::thread::Builder::new()
                .name("injection".into())
                .spawn(move || {
                    inject_thread(t, args, times, failed, stop);
                })?;
        }
        if args.probe {
            println!(
                "--probe : appuyez sur la touche ou le bouton voulu ({} s au plus, Ctrl+C pour finir).",
                args.duration
            );
        } else if let Some(t) = target {
            println!(
                "Suivi de {} : {} appuis attendus. Mode {}. Fin après {} s sans appui, ou {} s sans aucun appui depuis le départ ; Ctrl+C finit l'essai avec son récapitulatif.",
                t.label(),
                expected,
                if args.inject.is_some() {
                    "injection"
                } else {
                    "manuel (comptez vos appuis)"
                },
                args.idle_stop,
                args.first_press_timeout
            );
        }
        STATE.with_borrow_mut(|s| {
            *s = Some(State {
                args: args.clone(),
                target,
                expected,
                started: Instant::now(),
                raw: Seen::default(),
                raw_down: false,
                raw_autorepeat: 0,
                raw_injected: 0,
                raw_physical: 0,
                raw_coarse_ms: Vec::new(),
                other_events: 0,
                poll: poll.clone(),
                inject_times: inject_times.clone(),
                last_press: None,
                front_first: None,
                poll_seen: 0,
                fronts: Vec::new(),
                last_front_sample: None,
                end: None,
                stop: inject_stop.clone(),
            });
        });
        // SAFETY: minuterie de 100 ms sur notre fenêtre, puis boucle de
        // messages classique de ce fil.
        unsafe {
            SetTimer(Some(hwnd), 1, 100, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        stop.store(true, Ordering::Relaxed);
        if let Some(h) = poll_thread_handle {
            let _ = h.join();
        }
        let front_end = Foreground::take();
        let Some(state) = STATE.with_borrow_mut(Option::take) else {
            return Ok(());
        };
        if args.probe {
            return Ok(());
        }
        let failed = inject_failed.lock().map(|f| *f).unwrap_or(0);
        report(&state, raw_ok, elevated, &front_end, failed);
        Ok(())
    }

    /// Écarts appariés (ms) entre deux séries d'instants : pour chaque
    /// instant de `a`, le plus proche de `b` à moins de 100 ms.
    fn pair_gaps(a: &[u64], b: &[u64]) -> Vec<f64> {
        let mut out = Vec::new();
        let mut j = 0;
        for &t in a {
            while j + 1 < b.len() && b[j + 1] <= t {
                j += 1;
            }
            let best = [b.get(j), b.get(j + 1)]
                .into_iter()
                .flatten()
                .map(|&u| (u as i64 - t as i64) as f64 / 1e6)
                .min_by(|x, y| x.abs().total_cmp(&y.abs()));
            if let Some(gap) = best.filter(|g| g.abs() < 100.0) {
                out.push(gap);
            }
        }
        out
    }

    /// Délais envoi → réception (ms) : chaque envoi apparié à la première
    /// réception qui le suit de moins de 100 ms.
    fn inject_latencies(sent: &[u64], seen: &[u64]) -> Vec<f64> {
        let mut out = Vec::new();
        let mut j = 0;
        for &t in sent {
            while j < seen.len() && seen[j] < t {
                j += 1;
            }
            if let Some(&r) = seen.get(j) {
                let ms = (r - t) as f64 / 1e6;
                if ms < 100.0 {
                    out.push(ms);
                    j += 1;
                }
            }
        }
        out
    }

    fn report(
        s: &State,
        raw_ok: bool,
        elevated: Option<bool>,
        front_end: &Foreground,
        inject_failed: u64,
    ) {
        let Some(target) = s.target else { return };
        let poll = s.poll.lock().ok();
        let empty = PollState::default();
        let p = poll.as_deref().unwrap_or(&empty);
        let inject = s.inject_times.lock().map(|v| v.clone()).unwrap_or_default();
        let injecting = s.args.inject.is_some();
        let raw_lat = Stats::of(&inject_latencies(&inject, &s.raw.downs));
        let poll_lat = Stats::of(&inject_latencies(&inject, &p.seen.downs));
        let raw_under = inject_latencies(&inject, &s.raw.downs)
            .iter()
            .filter(|&&m| m < 20.0)
            .count();
        let poll_under = inject_latencies(&inject, &p.seen.downs)
            .iter()
            .filter(|&&m| m < 20.0)
            .count();
        let gaps = Stats::of(&pair_gaps(&s.raw.downs, &p.seen.downs));
        let coarse = Stats::of(&s.raw_coarse_ms);
        let intervals = Stats::of(&p.intervals);
        let machine = measure::machine();
        let end = s.end.clone().unwrap_or_else(|| "fenêtre fermée".into());
        let elapsed = s.started.elapsed().as_secs_f64();
        let front_first = s.front_first.clone().unwrap_or_default();
        let mode = if injecting { "injection" } else { "manuel" };

        println!();
        println!("=== T21 windows_hotkey : mode {mode}, fin : {end} ({elapsed:.1} s) ===");
        println!("machine : {machine}");
        println!(
            "cet exemple élevé (administrateur) : {} (attendu : non)",
            json_bool(elevated)
        );
        println!(
            "suivi : {} ; appuis attendus {}",
            target.label(),
            s.expected
        );
        println!(
            "Raw Input (RIDEV_INPUTSINK) : {} — appuis vus {} sur {} ; relâchements {} ; répétitions ignorées {} ; physiques {}, injectés {}",
            if raw_ok { "inscrit" } else { "NON INSCRIT" },
            s.raw.downs.len(),
            s.expected,
            s.raw.ups,
            s.raw_autorepeat,
            s.raw_physical,
            s.raw_injected
        );
        println!(
            "scrutation (GetAsyncKeyState, toutes les {} ms) : appuis vus {} sur {} ; relâchements {} ; appuis courts rattrapés {} ; lectures {} ; intervalle réel {} ; max {:.2} ms",
            s.args.poll_interval_ms,
            p.seen.downs.len(),
            s.expected,
            p.seen.ups,
            p.short_presses,
            p.reads,
            intervals.text(),
            p.max_interval_ms
        );
        if injecting {
            println!(
                "injection : {} envois réussis, {} refusés par SendInput",
                inject.len(),
                inject_failed
            );
            println!(
                "délai envoi → Raw Input : {} ; sous 20 ms : {raw_under}/{}",
                raw_lat.text(),
                inject.len()
            );
            println!(
                "délai envoi → scrutation : {} ; sous 20 ms : {poll_under}/{}",
                poll_lat.text(),
                inject.len()
            );
        } else {
            println!(
                "délai appui → réception : non mesurable en mode manuel (Windows ne date pas finement les saisies) ; voir --inject"
            );
        }
        println!(
            "écart scrutation − Raw Input, appui par appui (positif : Raw Input d'abord) : {}",
            gaps.text()
        );
        println!(
            "délai grossier Raw Input (GetTickCount − GetMessageTime, résolution ~16 ms) : {}",
            coarse.text()
        );
        println!(
            "autres touches ou boutons vus par Raw Input : {}",
            s.other_events
        );
        println!("premier plan au premier appui : {}", front_first.text());
        for f in &s.fronts {
            println!("premier plan vu pendant l'essai : {}", f.text());
        }
        println!("premier plan à la fin : {}", front_end.text());
        if !injecting {
            println!(
                "→ comparer « appuis vus » de chaque méthode au nombre d'appuis comptés ({} prévus).",
                s.expected
            );
        }

        let json = format!(
            concat!(
                "{{\"test\":\"hotkey\",\"machine\":{},\"mode\":\"{}\",\"end\":{},\"duration_s\":{:.1},",
                "\"self_elevated\":{},\"target\":{},\"expected\":{},",
                "\"raw\":{{\"registered\":{},\"downs\":{},\"ups\":{},\"autorepeat\":{},\"physical\":{},\"injected\":{},",
                "\"inject_latency\":{},\"under_20ms\":{},\"coarse_delay\":{}}},",
                "\"poll\":{{\"interval_ms\":{},\"downs\":{},\"ups\":{},\"short_presses\":{},\"reads\":{},",
                "\"real_interval\":{},\"max_interval_ms\":{:.3},\"inject_latency\":{},\"under_20ms\":{}}},",
                "\"poll_minus_raw\":{},\"inject_sent\":{},\"inject_failed\":{},\"other_events\":{},",
                "\"front_first\":{},\"front_end\":{},\"fronts_seen\":[{}]}}"
            ),
            json_str(&machine),
            mode,
            json_str(&end),
            elapsed,
            json_bool(elevated),
            json_str(&target.label()),
            s.expected,
            raw_ok,
            s.raw.downs.len(),
            s.raw.ups,
            s.raw_autorepeat,
            s.raw_physical,
            s.raw_injected,
            if injecting {
                raw_lat.json()
            } else {
                "null".into()
            },
            if injecting {
                raw_under.to_string()
            } else {
                "null".into()
            },
            coarse.json(),
            s.args.poll_interval_ms,
            p.seen.downs.len(),
            p.seen.ups,
            p.short_presses,
            p.reads,
            intervals.json(),
            p.max_interval_ms,
            if injecting {
                poll_lat.json()
            } else {
                "null".into()
            },
            if injecting {
                poll_under.to_string()
            } else {
                "null".into()
            },
            gaps.json(),
            inject.len(),
            inject_failed,
            s.other_events,
            front_first.json(),
            front_end.json(),
            s.fronts
                .iter()
                .map(Foreground::json)
                .collect::<Vec<_>>()
                .join(","),
        );
        measure::emit_json(&json, s.args.out.as_deref());
    }
}
