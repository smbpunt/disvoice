//! Real windows opened by the tests, each on its own thread: one that answers,
//! or one frozen (its thread no longer reads its messages).

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_client_core::media::SourceKey;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::w;

use super::picker::window_key;

/// Title of the test windows.
pub(super) const TITLE: &str = "Disvoice test window";

/// Does the window read its messages?
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mood {
    Alive,
    Frozen,
}

/// Plain red window on its own thread, closed when dropped.
pub(super) struct TestWindow {
    pub(super) hwnd: isize,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: arguments given by the system, passed on unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Handles the messages waiting for this thread's windows.
fn read_messages() {
    let mut message = MSG::default();
    // SAFETY: messages of this thread, read into a local.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

fn live(mood: Mood, ready: &Sender<isize>, stopped: &Receiver<()>) {
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        // SAFETY: a brush that the class keeps until the process ends.
        hbrBackground: unsafe { CreateSolidBrush(COLORREF(0x00_00_ff)) },
        lpszClassName: w!("DisvoiceTestWindow"),
        ..WNDCLASSW::default()
    };
    // SAFETY: the class may already be registered by another test: the
    // window is then created with it. Destroyed below, on this thread.
    let window = unsafe {
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Disvoice test window"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            50,
            50,
            640,
            400,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    read_messages();
    ready.send(window.0 as isize).unwrap();
    while stopped.try_recv() == Err(TryRecvError::Empty) {
        if mood == Mood::Alive {
            read_messages();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    // SAFETY: window of this thread, destroyed once.
    unsafe { DestroyWindow(window) }.unwrap();
}

impl TestWindow {
    pub(super) fn open(mood: Mood) -> Self {
        let (ready, opened) = channel();
        let (stop, stopped) = channel();
        let thread = std::thread::spawn(move || live(mood, &ready, &stopped));
        let hwnd = opened.recv_timeout(Duration::from_secs(10)).unwrap();
        Self {
            hwnd,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    pub(super) fn key(&self) -> SourceKey {
        window_key(self.hwnd, std::process::id())
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}
