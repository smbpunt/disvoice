//! A window, its loop and a private root for the folders of the players.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use disvoice_client_core::player::{
    PlayerError, PlayerEvent, PlayerEvents, PlayerFault, PlayerFrame, PlayerMute, PlayerSetup,
    PlayerSound, PlayerVolume,
};
use disvoice_protocol::VideoId;
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    TranslateMessage, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

use super::super::super::link::PageLink;
use super::super::super::windows_rules::evaluation;
use super::super::start::Component;
use super::super::{SystemPlayer, open};

/// Longest wait: the first opening of a runner took 9.5 s (T202).
pub(super) const WAIT: Duration = Duration::from_secs(60);

/// Where the player is laid.
pub(super) const FRAME: PlayerFrame = PlayerFrame {
    x: 100.0,
    y: 50.0,
    width: 640.0,
    height: 360.0,
};

/// Runs the loop of this thread until this is true; `false` if it never is.
pub(super) fn pump_until(mut done: impl FnMut() -> bool, within: Duration) -> bool {
    let start = Instant::now();
    loop {
        let mut message = MSG::default();
        // SAFETY: the loop of this thread, with a message of ours.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if done() {
            return true;
        }
        if start.elapsed() > within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Stands for GPUI's window.
struct Handle(HWND);

impl HasWindowHandle for Handle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let number = std::num::NonZeroIsize::new(self.0.0 as isize).unwrap();
        let handle = RawWindowHandle::Win32(Win32WindowHandle::new(number));
        // SAFETY: the window lives as long as its bench.
        Ok(unsafe { WindowHandle::borrow_raw(handle) })
    }
}

pub(super) struct Bench {
    window: HWND,
    root: PathBuf,
    heard: Rc<RefCell<Vec<PlayerEvent>>>,
    browsed: Rc<RefCell<Vec<String>>>,
}

impl Bench {
    pub(super) fn new() -> Self {
        static BENCHES: AtomicU32 = AtomicU32::new(0);
        let number = BENCHES.fetch_add(1, Ordering::Relaxed);
        let name = format!("disvoice-player-test-{}-{number}", std::process::id());
        // SAFETY: the apartment of the interface, as GPUI enters it, and a
        // window of a class of the system, both of this thread.
        let window = unsafe {
            OleInitialize(None).unwrap();
            let (style, look) = (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW | WS_VISIBLE);
            let (class, title) = (w!("STATIC"), w!("Disvoice"));
            CreateWindowExW(
                style, class, title, look, 40, 40, 900, 700, None, None, None, None,
            )
        };
        Self {
            window: window.unwrap(),
            root: std::env::temp_dir().join(name),
            heard: Rc::default(),
            browsed: Rc::default(),
        }
    }

    pub(super) fn window(&self) -> HWND {
        self.window
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// Everything in the root: folders and locks.
    pub(super) fn folders(&self) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(&self.root).into_iter().flatten();
        entries.map(|entry| entry.unwrap().path()).collect()
    }

    pub(super) fn heard(&self) -> Vec<PlayerEvent> {
        self.heard.borrow().clone()
    }

    /// Links given to the browser of the person, which never opens here.
    pub(super) fn browsed(&self) -> Vec<String> {
        self.browsed.borrow().clone()
    }

    pub(super) fn link(&self) -> PageLink {
        let setup = PlayerSetup {
            video: VideoId::new("dQw4w9WgXcQ").unwrap(),
            sound: PlayerSound {
                volume: PlayerVolume::from_level(0.5),
                mute: PlayerMute::Off,
            },
        };
        let sink = Rc::clone(&self.heard);
        let events: PlayerEvents = Box::new(move |event| sink.borrow_mut().push(event));
        PageLink::new(&setup, events)
    }

    pub(super) fn browse(&self) -> Box<dyn Fn(&str)> {
        let sink = Rc::clone(&self.browsed);
        Box::new(move |address: &str| sink.borrow_mut().push(address.to_owned()))
    }

    pub(super) fn open(&mut self, component: &Component) -> Result<SystemPlayer, PlayerError> {
        let window = Handle(self.window);
        open(component, &self.root, &window, self.link(), self.browse())
    }

    /// Waits until our page, served from memory, was heard: cut from the
    /// network, it says that YouTube does not answer.
    pub(super) fn wait_for_the_page(&self) {
        let broken = PlayerEvent::Failed(PlayerFault::Broken);
        assert!(pump_until(|| !self.heard.borrow().is_empty(), WAIT));
        assert_eq!(self.heard(), [broken]);
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        // SAFETY: the window and the apartment of this bench, on its thread.
        unsafe {
            let _ = DestroyWindow(self.window);
            OleUninitialize();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// What this script gives in the page of the player, as JSON.
pub(super) fn ask(player: &SystemPlayer, script: &str) -> String {
    evaluate(player, script, false)
}

/// The same, as if the person had just clicked.
pub(super) fn click(player: &SystemPlayer, script: &str) -> String {
    evaluate(player, script, true)
}

fn evaluate(player: &SystemPlayer, script: &str, clicked: bool) -> String {
    let answer = protocol(player, "Runtime.evaluate", &evaluation(script, clicked));
    // {"result":{"type":"string","value":"…"}}
    let value = answer.split_once("\"value\":").map(|(_, value)| value);
    let value = value.and_then(|value| value.strip_suffix("}}"));
    value
        .unwrap_or_else(|| panic!("{script}: {answer}"))
        .to_owned()
}

/// Presses and releases the mouse in the middle of the player, seen by the web
/// view alone: the pointer of the screen does not move.
pub(super) fn press(player: &SystemPlayer) {
    let at = |edge| ask(player, &format!("Math.round({edge} / 2)"));
    let (x, y) = (at("innerWidth"), at("innerHeight"));
    for kind in ["mousePressed", "mouseReleased"] {
        let event =
            format!(r#"{{"type":"{kind}","x":{x},"y":{y},"button":"left","clickCount":1}}"#);
        protocol(player, "Input.dispatchMouseEvent", &event);
    }
}

fn protocol(player: &SystemPlayer, method: &str, asked: &str) -> String {
    let web = player.stage.browser().unwrap().web;
    let answer: Rc<RefCell<Option<String>>> = Rc::default();
    let sink = Rc::clone(&answer);
    let done =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, value| {
            *sink.borrow_mut() = Some(result.map_or_else(|error| error.to_string(), |()| value));
            Ok(())
        }));
    let (method, asked) = (HSTRING::from(method), HSTRING::from(asked));
    // SAFETY: on the thread of the web view.
    unsafe { web.CallDevToolsProtocolMethod(&method, &asked, &done) }.unwrap();
    assert!(pump_until(|| answer.borrow().is_some(), WAIT), "{asked}");
    answer.take().unwrap()
}
