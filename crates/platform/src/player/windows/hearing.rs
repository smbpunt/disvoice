//! What comes back from the web view: the messages of our page, its end, who
//! has the keyboard.

use std::rc::Weak;
use std::time::Instant;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, ICoreWebView2,
    ICoreWebView2AcceleratorKeyPressedEventArgs, ICoreWebView2Controller,
    ICoreWebView2ProcessFailedEventArgs, ICoreWebView2ProcessFailedEventArgs2,
    ICoreWebView2WebMessageReceivedEventArgs,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, FocusChangedEventHandler, NavigationCompletedEventHandler,
    ProcessFailedEventHandler, WebMessageReceivedEventHandler,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_KEYDOWN, WM_KEYUP};
use windows::core::{Interface as _, Result};

use super::super::address::PAGE_ADDRESS;
use super::super::windows_rules::{is_the_player, repeats};
use super::guard::{flag, live, run};
use super::stage::Stage;
use super::start::text;

/// Its messages, and its end.
pub(super) fn hear_the_page(stage: &Weak<Stage>, web: &ICoreWebView2) -> Result<()> {
    let weak = Weak::clone(stage);
    let said = WebMessageReceivedEventHandler::create(Box::new(move |web, said| {
        if let (Some(web), Some(said), Some(stage)) = (web, said, live(&weak)) {
            heard(&stage, &web, &said);
        }
        Ok(())
    }));
    let weak = Weak::clone(stage);
    let mut first = true;
    let loaded = NavigationCompletedEventHandler::create(Box::new(move |_, loaded| {
        // Ours; a later one is an address refused.
        let ours = std::mem::replace(&mut first, false);
        if let (true, Some(loaded), Some(stage)) = (ours, loaded, live(&weak)) {
            // SAFETY: plain reading of a live notice.
            if !flag(|success| unsafe { loaded.IsSuccess(success) })? {
                stage.lost("not loaded");
            }
        }
        Ok(())
    }));
    let weak = Weak::clone(stage);
    let failed = ProcessFailedEventHandler::create(Box::new(move |_, failed| {
        let Some(failed) = failed else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: plain reading of a live notice, in a local value.
        unsafe { failed.ProcessFailedKind(&mut kind)? };
        let ends = match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => true,
            // Advertisements have processes of their own.
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => {
                held_the_player(&failed).unwrap_or(true)
            }
            // The others are started again by WebView2 itself.
            _ => false,
        };
        if let Some(stage) = live(&weak).filter(|_| ends) {
            stage.lost("its process ended");
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: objects that the web view keeps.
    unsafe {
        web.add_WebMessageReceived(&said, &mut token)?;
        web.add_NavigationCompleted(&loaded, &mut token)?;
        web.add_ProcessFailed(&failed, &mut token)
    }
}

fn heard(stage: &Stage, web: &ICoreWebView2, said: &ICoreWebView2WebMessageReceivedEventArgs) {
    // SAFETY: plain readings of a live message.
    let (from, message) = unsafe {
        let from = text(|from| said.Source(from));
        (from, text(|message| said.TryGetWebMessageAsString(message)))
    };
    // Our page alone; one that is not a text is nothing.
    let (Ok(from), Ok(message)) = (from, message) else {
        return;
    };
    if from != PAGE_ADDRESS {
        return;
    }
    stage.page_answered();
    if let Some(script) = stage.link().heard(Instant::now(), &message) {
        run(web, &script);
    }
}

/// Was the player of YouTube in the frames of this process?
fn held_the_player(failed: &ICoreWebView2ProcessFailedEventArgs) -> Result<bool> {
    let failed: ICoreWebView2ProcessFailedEventArgs2 = failed.cast()?;
    // SAFETY: plain readings of a live notice.
    unsafe {
        let frames = failed.FrameInfosForFailedProcess()?.GetIterator()?;
        while flag(|there| frames.HasCurrent(there))? {
            let frame = frames.GetCurrent()?;
            if is_the_player(&text(|address| frame.Source(address))?) {
                return Ok(true);
            }
            flag(|next| frames.MoveNext(next))?;
        }
    }
    Ok(false)
}

/// Who has the keyboard; Escape typed in the player reaches the client too.
pub(super) fn follow_the_keyboard(
    stage: &Weak<Stage>,
    controller: &ICoreWebView2Controller,
) -> Result<()> {
    let focus = |typed_in: bool| {
        let weak = Weak::clone(stage);
        FocusChangedEventHandler::create(Box::new(move |_, _| {
            if let Some(stage) = weak.upgrade() {
                stage.set_typed_in(typed_in);
            }
            Ok(())
        }))
    };
    let weak = Weak::clone(stage);
    let key = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, pressed| {
        let (Some(pressed), Some(stage)) = (pressed, live(&weak)) else {
            return Ok(());
        };
        pass_escape(&stage, &pressed)
    }));
    let mut token = 0;
    // SAFETY: objects that the web view keeps.
    unsafe {
        controller.add_GotFocus(&focus(true), &mut token)?;
        controller.add_LostFocus(&focus(false), &mut token)?;
        controller.add_AcceleratorKeyPressed(&key, &mut token)
    }
}

/// Gives GPUI's window the key as if typed there. The page has it as well: it
/// closes its own menus with it. Held, it goes once. No other key is looked at.
fn pass_escape(stage: &Stage, pressed: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> Result<()> {
    let (mut key, mut kind, mut details) = (0, COREWEBVIEW2_KEY_EVENT_KIND::default(), 0);
    // SAFETY: plain readings of a live key, in local values.
    unsafe {
        pressed.VirtualKey(&mut key)?;
        pressed.KeyEventKind(&mut kind)?;
        pressed.KeyEventLParam(&mut details)?;
    }
    if key != u32::from(VK_ESCAPE.0) {
        return Ok(());
    }
    let message = match kind {
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN if repeats(details) => return Ok(()),
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN => WM_KEYDOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP => WM_KEYUP,
        // With Alt: a shortcut of Windows.
        _ => return Ok(()),
    };
    let (key, details) = (WPARAM(key as usize), LPARAM(details as isize));
    // SAFETY: the message of a key as Windows makes it, to our own window.
    unsafe { PostMessageW(Some(stage.window()), message, key, details) }
}
