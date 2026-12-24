//! List of shareable screens and windows (F117, F451). Windows has a
//! picker (`GraphicsCapturePicker`), but it does not say which window was
//! chosen, hence not its process, whose sound is needed (F122): the
//! list is built here and drawn by the client.
//!
//! A source is designated by a key that says what it is ([`Identity`]):
//! the same from one list to the next (F452), so nothing has to be
//! remembered between two calls.
//!
//! Sorting, filtering and keys are pure functions; the system calls are in
//! `picker/enumerate.rs`.

#[cfg(windows)]
mod enumerate;

#[cfg(windows)]
pub(super) use enumerate::{is_minimized, monitors, process_path, window_exists, windows};

use disvoice_client_core::media::{ScreenName, SourceKey, SourceOption, SourceTitle};
use disvoice_protocol::ShareSource;

/// What to capture: system handles, as integers to stay `Send`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// Screen: `HMONITOR` handle, just read.
    Monitor { handle: isize },
    /// Window: `HWND` handle and owning process (a handle
    /// reused by another window is not mistaken).
    Window { hwnd: isize, pid: u32 },
}

/// What a [`SourceKey`] designates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Identity {
    /// The screen with this key ([`find_monitor`]).
    Screen,
    /// Window: `HWND` handle and owning process.
    Window { hwnd: isize, pid: u32 },
}

/// Key of a window: its handle, then its process. The system only uses 32
/// bits of a handle, on 64-bit systems too.
pub(super) fn window_key(hwnd: isize, pid: u32) -> SourceKey {
    SourceKey(u64::from(hwnd as u32) << 32 | u64::from(pid))
}

/// Key of a screen: the number of its device (`\\.\DISPLAY1`), and no
/// process. `None` for a pseudo-screen without a number (`WinDisc`, in a
/// disconnected session), which shows nothing.
fn screen_key(device: &str) -> Option<SourceKey> {
    let number = device.strip_prefix(r"\\.\DISPLAY")?.parse::<u32>().ok()?;
    Some(SourceKey(u64::from(number) << 32))
}

/// Reads a key back.
pub(super) fn identity(key: SourceKey) -> Identity {
    match key.0 as u32 {
        0 => Identity::Screen,
        // Handles are sign-extended from 32 bits.
        pid => Identity::Window {
            hwnd: (key.0 >> 32) as u32 as i32 as isize,
            pid,
        },
    }
}

/// Screen as the system enumerates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawMonitor {
    pub(super) handle: isize,
    pub(super) device: String,
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) primary: bool,
}

/// Top-level window as the system enumerates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawWindow {
    pub(super) hwnd: isize,
    pub(super) title: String,
    pub(super) pid: u32,
    pub(super) exe: Option<String>,
    pub(super) visible: bool,
    /// Tool window (`WS_EX_TOOLWINDOW`): palettes, tooltips.
    pub(super) tool: bool,
    /// Window owned by another (dialog box).
    pub(super) owned: bool,
    /// Cloaked by DWM (suspended application, other virtual desktop).
    pub(super) cloaked: bool,
    /// Window of the system itself ([`is_system_class`]).
    pub(super) system: bool,
    /// Minimised in the taskbar.
    pub(super) minimized: bool,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl RawWindow {
    /// A window that a user recognises and may want to share;
    /// never one of the system's ([`is_system_class`]), nor
    /// Disvoice's own (`own_pid`), nor a minimised one, whose capture shows
    /// nothing (F451).
    fn is_shareable(&self, own_pid: u32) -> bool {
        self.visible
            && !self.system
            && !self.tool
            && !self.owned
            && !self.cloaked
            && !self.minimized
            && self.pid != 0
            && self.pid != own_pid
            && self.width > 0
            && self.height > 0
            && !self.title.trim().is_empty()
    }
}

/// Window class of the shell desktop (wallpaper and icons: it is a screen,
/// not a window), or of the double the system shows in place of a frozen
/// window: it belongs to another process, whose sound would be shared.
pub(super) fn is_system_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Ghost")
}

/// Builds the picker list: screens first (the primary one
/// first, then left to right), numbered; then the shareable
/// windows, in stacking order (the frontmost first).
pub(super) fn build_list(
    mut monitors: Vec<RawMonitor>,
    windows: Vec<RawWindow>,
    own_pid: u32,
) -> Vec<SourceOption> {
    monitors.sort_by_key(|monitor| (!monitor.primary, monitor.left, monitor.top));
    let screens = monitors
        .into_iter()
        .filter_map(|monitor| Some((screen_key(&monitor.device)?, monitor)))
        .enumerate()
        .map(|(index, (key, monitor))| SourceOption {
            key,
            kind: ShareSource::Screen,
            title: SourceTitle::Screen(ScreenName {
                rank: index + 1,
                primary: monitor.primary,
                width: monitor.width.unsigned_abs(),
                height: monitor.height.unsigned_abs(),
            }),
            process: None,
        });
    let windows = windows
        .into_iter()
        .filter(|window| window.is_shareable(own_pid))
        .map(|window| SourceOption {
            key: window_key(window.hwnd, window.pid),
            kind: ShareSource::Window,
            title: SourceTitle::Window(window.title.trim().to_owned()),
            process: window.exe,
        });
    screens.chain(windows).collect()
}

/// The screen with this key, if it is still plugged in (its handle changes
/// when the screens are plugged back in).
pub(super) fn find_monitor(monitors: Vec<RawMonitor>, key: SourceKey) -> Option<RawMonitor> {
    monitors
        .into_iter()
        .find(|monitor| screen_key(&monitor.device) == Some(key))
}

#[cfg(test)]
mod tests {
    use disvoice_client_core::i18n::{Lang, ShareText};

    use super::*;

    /// Label of a source as the client shows it in French.
    fn french(title: &SourceTitle) -> String {
        match title {
            SourceTitle::Screen(screen) => ShareText::Screen(*screen).text(Lang::Fr),
            SourceTitle::Window(title) => title.clone(),
        }
    }

    fn monitor(handle: isize, left: i32, primary: bool) -> RawMonitor {
        RawMonitor {
            handle,
            device: format!(r"\\.\DISPLAY{handle}"),
            left,
            top: 0,
            width: 1920,
            height: 1080,
            primary,
        }
    }

    fn window(hwnd: isize, title: &str, pid: u32) -> RawWindow {
        RawWindow {
            hwnd,
            title: title.into(),
            pid,
            exe: Some("app.exe".into()),
            visible: true,
            tool: false,
            owned: false,
            cloaked: false,
            system: false,
            minimized: false,
            width: 800,
            height: 600,
        }
    }

    #[test]
    fn screens_come_first_with_the_primary_one_numbered_1() {
        let list = build_list(
            vec![
                monitor(2, 1920, false),
                monitor(1, -1920, false),
                monitor(3, 0, true),
            ],
            vec![window(10, " Jeu ", 42)],
            7,
        );
        let titles: Vec<_> = list.iter().map(|entry| french(&entry.title)).collect();
        assert_eq!(
            titles,
            [
                "Écran 1 (principal) — 1920 × 1080",
                "Écran 2 — 1920 × 1080",
                "Écran 3 — 1920 × 1080",
                "Jeu"
            ]
        );
        assert_eq!(Some(list[1].key), screen_key(r"\\.\DISPLAY1"));
        assert_eq!(list[3].kind, ShareSource::Window);
        assert_eq!(list[3].process.as_deref(), Some("app.exe"));
        assert_eq!(list[3].key, window_key(10, 42));
    }

    #[test]
    fn hidden_tool_owned_untitled_and_own_windows_are_left_out() {
        let hidden = RawWindow {
            visible: false,
            ..window(1, "caché", 2)
        };
        let tool = RawWindow {
            tool: true,
            ..window(2, "palette", 2)
        };
        let owned = RawWindow {
            owned: true,
            ..window(3, "dialogue", 2)
        };
        let cloaked = RawWindow {
            cloaked: true,
            ..window(4, "suspendue", 2)
        };
        let empty = RawWindow {
            width: 0,
            ..window(5, "vide", 2)
        };
        let desktop = RawWindow {
            system: true,
            ..window(9, "Program Manager", 3)
        };
        let list = build_list(
            Vec::new(),
            vec![
                hidden,
                tool,
                owned,
                cloaked,
                empty,
                desktop,
                window(6, "   ", 2),
                window(7, "Disvoice", 99),
                window(8, "Navigateur", 2),
            ],
            99,
        );
        assert_eq!(list.len(), 1);
        assert_eq!(french(&list[0].title), "Navigateur");
        assert!(["Progman", "WorkerW", "Ghost"].map(is_system_class) == [true; 3]);
        assert!(!is_system_class("Chrome_WidgetWin_1"));
    }

    /// F451: their capture would show nothing.
    #[test]
    fn minimized_windows_are_left_out() {
        let reduced = RawWindow {
            minimized: true,
            ..window(1, "Lecteur", 2)
        };
        let list = build_list(
            vec![monitor(1, 0, true)],
            vec![reduced, window(2, "Éditeur", 2)],
            99,
        );
        let titles: Vec<_> = list.iter().map(|entry| french(&entry.title)).collect();
        assert_eq!(titles, ["Écran 1 (principal) — 1920 × 1080", "Éditeur"]);
    }

    /// F452: a refresh keeps the choice, whatever moved, was renamed,
    /// opened or closed around it.
    #[test]
    fn a_source_keeps_its_key_from_one_list_to_the_next() {
        let keys = |list: &[SourceOption]| list.iter().map(|entry| entry.key).collect::<Vec<_>>();
        let before = build_list(
            vec![monitor(1, 0, true), monitor(2, 1920, false)],
            vec![window(10, "Jeu", 42), window(11, "Notes", 43)],
            99,
        );
        // The screens swapped places and handles, a window came in front,
        // another changed its title, the last one closed.
        let moved = RawMonitor {
            handle: 77,
            ..monitor(2, 0, true)
        };
        let after = build_list(
            vec![moved, monitor(1, 1920, false)],
            vec![window(12, "Courrier", 44), window(10, "Jeu - pause", 42)],
            99,
        );
        let [first, second, game, _notes] = keys(&before)[..] else {
            panic!("{before:?}");
        };
        let kept = keys(&after);
        assert_eq!((kept[0], kept[1], kept[3]), (second, first, game));
        assert!(!keys(&before).contains(&kept[2]));
    }

    #[test]
    fn a_key_says_what_it_designates() {
        // Same handle for another process, same process with another window.
        let keys = [
            window_key(10, 42),
            window_key(10, 43),
            window_key(11, 42),
            window_key(-5, 42),
            screen_key(r"\\.\DISPLAY10").unwrap(),
            screen_key(r"\\.\DISPLAY1").unwrap(),
        ];
        let read: Vec<_> = keys.into_iter().map(identity).collect();
        let window = |hwnd, pid| Identity::Window { hwnd, pid };
        assert_eq!(
            read,
            [
                window(10, 42),
                window(10, 43),
                window(11, 42),
                window(-5, 42),
                Identity::Screen,
                Identity::Screen
            ]
        );
        let distinct: std::collections::HashSet<_> = keys.into_iter().collect();
        assert_eq!(distinct.len(), keys.len());
    }

    #[test]
    fn a_monitor_is_found_again_by_its_device_name() {
        let monitors = || vec![monitor(5, 0, true), monitor(6, 1920, false)];
        let found = |device| find_monitor(monitors(), screen_key(device).unwrap());
        assert_eq!(found(r"\\.\DISPLAY6").map(|screen| screen.handle), Some(6));
        assert_eq!(found(r"\\.\DISPLAY9"), None);
    }

    #[test]
    fn the_pseudo_screen_of_a_disconnected_session_is_left_out() {
        let disconnected = RawMonitor {
            device: "WinDisc".into(),
            ..monitor(1, 0, true)
        };
        let list = build_list(vec![disconnected, monitor(2, 0, false)], Vec::new(), 99);
        assert_eq!(list.len(), 1);
        assert_eq!(french(&list[0].title), "Écran 1 — 1920 × 1080");
    }
}
