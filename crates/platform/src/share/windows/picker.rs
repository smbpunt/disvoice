//! Liste des écrans et des fenêtres partageables (F117). Windows a un
//! sélecteur (`GraphicsCapturePicker`), mais il ne dit pas quelle fenêtre a
//! été choisie, donc pas son processus, dont il faut le son (F122) : la
//! liste est construite ici et dessinée par le client (T31).
//!
//! Le tri et le filtre sont des fonctions pures ([`build_list`]) ; les
//! appels au système sont dans `picker/enumerate.rs`.

#[cfg(windows)]
mod enumerate;

#[cfg(windows)]
pub(super) use enumerate::{monitors, window_exists, windows};

use disvoice_client_core::media::{ScreenName, SourceTitle};
use disvoice_protocol::ShareSource;

/// Source partageable, telle que le sélecteur du client la montre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEntry {
    /// Écran entier ou fenêtre.
    pub kind: ShareSource,
    /// Écran (rang, principal, définition), dont le client forme le
    /// libellé dans sa langue, ou titre de la fenêtre.
    pub title: SourceTitle,
    /// Exécutable de la fenêtre (`firefox.exe`) ; `None` pour un écran ou
    /// un processus illisible.
    pub process: Option<String>,
    /// Fenêtre réduite dans la barre des tâches : listée, mais sa capture
    /// ne montre rien tant qu'elle n'est pas restaurée (à signaler à
    /// l'utilisateur). Toujours `false` pour un écran.
    pub minimized: bool,
    /// Ce qu'il faut rendre à [`open`](super::open) pour partager cette
    /// source.
    pub choice: SourceChoice,
}

/// Source choisie, à passer à [`open`](super::open). Opaque : poignées du
/// système, revérifiées à l'ouverture (la fenêtre a pu se fermer, l'écran
/// se débrancher).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChoice(pub(super) Target);

/// Poignées d'une source, en entiers pour rester `Send`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// Écran : poignée `HMONITOR` et nom du périphérique (`\\.\DISPLAY1`),
    /// qui la retrouve si elle a changé.
    Monitor { handle: isize, device: String },
    /// Fenêtre : poignée `HWND` et processus propriétaire (une poignée
    /// réutilisée par une autre fenêtre n'est pas confondue).
    Window { hwnd: isize, pid: u32 },
}

/// Écran tel que l'énumère le système.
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

/// Fenêtre de premier niveau telle que l'énumère le système.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawWindow {
    pub(super) hwnd: isize,
    pub(super) title: String,
    pub(super) pid: u32,
    pub(super) exe: Option<String>,
    pub(super) visible: bool,
    /// Fenêtre d'outil (`WS_EX_TOOLWINDOW`) : palettes, bulles.
    pub(super) tool: bool,
    /// Fenêtre possédée par une autre (boîte de dialogue).
    pub(super) owned: bool,
    /// Masquée par DWM (application suspendue, autre bureau virtuel).
    pub(super) cloaked: bool,
    /// Bureau du shell (« Program Manager », classes `Progman`, `WorkerW`).
    pub(super) shell: bool,
    /// Réduite dans la barre des tâches.
    pub(super) minimized: bool,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl RawWindow {
    /// Une fenêtre qu'un utilisateur reconnaît et peut vouloir partager ;
    /// jamais le bureau du shell (c'est un écran, pas une fenêtre) ni
    /// celles de Disvoice (`own_pid`).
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

/// Classe de fenêtre du bureau du shell (fond d'écran et icônes).
pub(super) fn is_shell_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW")
}

/// Construit la liste du sélecteur : écrans d'abord (le principal en
/// premier, puis de gauche à droite), numérotés ; puis les fenêtres
/// partageables, dans l'ordre d'empilement (la plus en avant d'abord).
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

/// Poignée actuelle de l'écran `device` (elle change quand les écrans
/// sont rebranchés).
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

    /// Libellé d'une source tel que le client le montre en français.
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
