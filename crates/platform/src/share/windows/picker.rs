//! List of shareable screens and windows (F117). Windows has a
//! picker (`GraphicsCapturePicker`), but it does not say which window was
//! chosen, hence not its process, whose sound is needed (F122): the
//! list is built here and drawn by the client (T31).
//!
//! Sorting and filtering are pure functions ([`build_list`]); the
//! system calls are in `picker/enumerate.rs`.

#[cfg(windows)]
mod enumerate;

#[cfg(windows)]
pub(super) use enumerate::{monitors, window_exists, windows};

use disvoice_client_core::media::{ScreenName, SourceTitle};
use disvoice_protocol::ShareSource;

/// Shareable source, as the client's picker shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEntry {
    /// Whole screen or window.
    pub kind: ShareSource,
    /// Screen (rank, primary, resolution), from which the client forms the
    /// label in its language, or window title.
    pub title: SourceTitle,
    /// Window's executable (`firefox.exe`); `None` for a screen or an
    /// unreadable process.
    pub process: Option<String>,
    /// Window minimised in the taskbar: listed, but its capture
    /// shows nothing until it is restored (to be reported to
    /// the user). Always `false` for a screen.
    pub minimized: bool,
    /// What must be given back to [`open`](super::open) to share this
    /// source.
    pub choice: SourceChoice,
}

/// Chosen source, to pass to [`open`](super::open). Opaque: system
/// handles, rechecked at opening (the window may have closed, the screen
/// been unplugged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChoice(pub(super) Target);

/// Handles of a source, as integers to stay `Send`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// Screen: `HMONITOR` handle and device name (`\\.\DISPLAY1`),
    /// which finds it again if it changed.
    Monitor { handle: isize, device: String },
    /// Window: `HWND` handle and owning process (a handle
    /// reused by another window is not mistaken).
    Window { hwnd: isize, pid: u32 },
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
    /// Shell desktop ("Program Manager", classes `Progman`, `WorkerW`).
    pub(super) shell: bool,
    /// Minimised in the taskbar.
    pub(super) minimized: bool,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl RawWindow {
    /// A window that a user recognises and may want to share;
    /// never the shell desktop (it is a screen, not a window) nor
    /// Disvoice's own (`own_pid`).
    fn is_shareable(&self, own_pid: u32) -> bool {
        self.visible
            && !self.shell
            && !self.tool
            && !self.owned
            && !self.cloaked
            && self.pid != own_pid
            && self.width > 0
            && self.height > 0
            && !self.title.trim().is_empty()
    }
}

/// Window class of the shell desktop (wallpaper and icons).
pub(super) fn is_shell_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW")
}

/// Builds the picker list: screens first (the primary one
/// first, then left to right), numbered; then the shareable
/// windows, in stacking order (the frontmost first).
pub(super) fn build_list(
    mut monitors: Vec<RawMonitor>,
    windows: Vec<RawWindow>,
    own_pid: u32,
) -> Vec<SourceEntry> {
    monitors.sort_by_key(|monitor| (!monitor.primary, monitor.left, monitor.top));
    let screens = monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| SourceEntry {
            kind: ShareSource::Screen,
            title: SourceTitle::Screen(ScreenName {
                rank: index + 1,
                primary: monitor.primary,
                width: monitor.width.unsigned_abs(),
                height: monitor.height.unsigned_abs(),
            }),
            process: None,
            minimized: false,
            choice: SourceChoice(Target::Monitor {
                handle: monitor.handle,
                device: monitor.device,
            }),
        });
    let windows = windows
        .into_iter()
        .filter(|window| window.is_shareable(own_pid))
        .map(|window| SourceEntry {
            kind: ShareSource::Window,
            title: SourceTitle::Window(window.title.trim().to_owned()),
            process: window.exe,
            minimized: window.minimized,
            choice: SourceChoice(Target::Window {
                hwnd: window.hwnd,
                pid: window.pid,
            }),
        });
    screens.chain(windows).collect()
}

/// Current handle of screen `device` (it changes when the screens
/// are plugged back in).
pub(super) fn find_monitor(monitors: &[RawMonitor], device: &str) -> Option<isize> {
    monitors
        .iter()
        .find(|monitor| monitor.device == device)
        .map(|monitor| monitor.handle)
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
            shell: false,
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
        assert_eq!(
            list[1].choice,
            SourceChoice(Target::Monitor {
                handle: 1,
                device: r"\\.\DISPLAY1".into()
            })
        );
        assert_eq!(list[3].kind, ShareSource::Window);
        assert_eq!(list[3].process.as_deref(), Some("app.exe"));
        assert_eq!(
            list[3].choice,
            SourceChoice(Target::Window { hwnd: 10, pid: 42 })
        );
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
            shell: true,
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
        assert!(is_shell_class("Progman") && is_shell_class("WorkerW"));
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn minimized_windows_are_listed_and_marked() {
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
        let marks: Vec<_> = titles
            .iter()
            .zip(&list)
            .map(|(title, entry)| (title.as_str(), entry.minimized))
            .collect();
        assert_eq!(
            marks,
            [
                ("Écran 1 (principal) — 1920 × 1080", false),
                ("Lecteur", true),
                ("Éditeur", false)
            ]
        );
    }

    #[test]
    fn a_monitor_is_found_again_by_its_device_name() {
        let monitors = [monitor(5, 0, true), monitor(6, 1920, false)];
        assert_eq!(find_monitor(&monitors, r"\\.\DISPLAY6"), Some(6));
        assert_eq!(find_monitor(&monitors, r"\\.\DISPLAY9"), None);
    }
}
