//! What the web view may do (F537): show our page, served from memory, and the
//! player of YouTube in it. All it can refuse is refused here, before our page
//! opens; a refusal that cannot be set leaves the player closed.
//!
//! The refusals hold whatever happens to the player: they never depend on the
//! [`Stage`], which only hears of links and messages.

use std::rc::{Rc, Weak};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, ICoreWebView2,
    ICoreWebView2_4, ICoreWebView2_10, ICoreWebView2_18, ICoreWebView2Controller,
    ICoreWebView2Controller4, ICoreWebView2Environment, ICoreWebView2Settings8,
    ICoreWebView2WebResourceRequestedEventArgs,
};
use webview2_com::{
    BasicAuthenticationRequestedEventHandler, CallDevToolsProtocolMethodCompletedHandler,
    DownloadStartingEventHandler, LaunchingExternalUriSchemeEventHandler,
    PermissionRequestedEventHandler, WebResourceRequestedEventHandler,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{BOOL, HSTRING, Interface as _, Result, w};

use super::super::PAGE;
use super::super::address::PAGE_ADDRESS;
use super::super::windows_rules::evaluation;
use super::stage::{Browser, Stage};
use super::start::text;
use super::{hearing, openings};

/// Given with our page. The second line closes these to every frame, YouTube's
/// included, before anyone is asked; a video taken out of the page would no
/// longer be where the client shows it (F533).
const HEADERS: &str = "Content-Type: text/html; charset=utf-8\r\n\
    Permissions-Policy: camera=(), microphone=(), display-capture=(), geolocation=(), \
    picture-in-picture=()";

/// Sets all the refusals, and hears what is left.
pub(super) fn set(
    stage: &Weak<Stage>,
    environment: &ICoreWebView2Environment,
    browser: &Browser,
) -> Result<()> {
    close_the_browser(&browser.web, &browser.controller)?;
    refuse_what_is_asked(&browser.web)?;
    serve_the_page(environment, &browser.web)?;
    openings::judge_the_page(stage, &browser.web)?;
    openings::judge_the_frames(stage, &browser.web)?;
    hearing::hear_the_page(stage, &browser.web)?;
    hearing::follow_the_keyboard(stage, &browser.controller)
}

/// Opens our page, the only one ever opened.
pub(super) fn open_page(web: &ICoreWebView2) -> Result<()> {
    // SAFETY: plain call, with a text that lives through it.
    unsafe { web.Navigate(&HSTRING::from(PAGE_ADDRESS)) }
}

/// Runs this script in the page, without waiting; not as a click.
pub(super) fn run(web: &ICoreWebView2, script: &str) {
    let asked = HSTRING::from(evaluation(script, false));
    let ignored = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    // SAFETY: on the thread of the web view, with texts that live through the
    // call and an object that it keeps.
    let told = unsafe { web.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &asked, &ignored) };
    if let Err(error) = told {
        tracing::debug!("page of the player: not told, {error}");
    }
}

/// None of what makes a browser of it: menus, tools, shortcuts, boxes.
fn close_the_browser(web: &ICoreWebView2, controller: &ICoreWebView2Controller) -> Result<()> {
    // SAFETY: plain settings, on the thread of the web view.
    unsafe {
        let settings: ICoreWebView2Settings8 = web.Settings()?.cast()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsBuiltInErrorPageEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetIsPinchZoomEnabled(false)?;
        settings.SetIsSwipeNavigationEnabled(false)?;
        settings.SetIsPasswordAutosaveEnabled(false)?;
        settings.SetIsGeneralAutofillEnabled(false)?;
        // SmartScreen would tell Microsoft what is opened; only the addresses
        // of `address` ever are.
        settings.SetIsReputationCheckingRequired(false)?;
        // A file dropped on the player is not given to the page.
        let controller: ICoreWebView2Controller4 = controller.cast()?;
        controller.SetAllowExternalDrop(false)
    }
}

/// No to the camera, the microphone, the files and the rest; no download; no
/// other program; no box for a password.
///
/// WebView2 has no refusal for the box by which a page asks the person for a
/// file: it opens only at a click, and gives only the file chosen.
fn refuse_what_is_asked(web: &ICoreWebView2) -> Result<()> {
    let permission = PermissionRequestedEventHandler::create(Box::new(|_, asked| {
        // SAFETY: called with a live question, answered at once.
        asked.map_or(Ok(()), |asked| unsafe {
            asked.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)
        })
    }));
    let download = DownloadStartingEventHandler::create(Box::new(|_, asked| {
        // SAFETY: as above.
        asked.map_or(Ok(()), |asked| unsafe {
            asked.SetCancel(true)?;
            asked.SetHandled(true)
        })
    }));
    let program = LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, asked| {
        // SAFETY: as above.
        asked.map_or(Ok(()), |asked| unsafe { asked.SetCancel(true) })
    }));
    let password = BasicAuthenticationRequestedEventHandler::create(Box::new(|_, asked| {
        // SAFETY: as above.
        asked.map_or(Ok(()), |asked| unsafe { asked.SetCancel(true) })
    }));
    let mut token = 0;
    // SAFETY: objects that the web view keeps; the token, which would take
    // them off, is not needed: they go with the web view.
    unsafe {
        web.add_PermissionRequested(&permission, &mut token)?;
        web.cast::<ICoreWebView2_4>()?
            .add_DownloadStarting(&download, &mut token)?;
        web.cast::<ICoreWebView2_10>()?
            .add_BasicAuthenticationRequested(&password, &mut token)?;
        web.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(&program, &mut token)
    }
}

/// Answers from memory for our own address: nothing of it is ever asked to
/// the network.
fn serve_the_page(environment: &ICoreWebView2Environment, web: &ICoreWebView2) -> Result<()> {
    let maker = environment.clone();
    let served = WebResourceRequestedEventHandler::create(Box::new(move |_, asked| {
        asked.map_or(Ok(()), |asked| answer(&maker, &asked))
    }));
    let ours = HSTRING::from(format!("{PAGE_ADDRESS}*"));
    let mut token = 0;
    // SAFETY: a text that lives through the call, an object kept by the web
    // view.
    unsafe {
        web.AddWebResourceRequestedFilter(&ours, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        web.add_WebResourceRequested(&served, &mut token)
    }
}

fn answer(
    maker: &ICoreWebView2Environment,
    asked: &ICoreWebView2WebResourceRequestedEventArgs,
) -> Result<()> {
    // SAFETY: a live question, answered at once; the stream copies the page.
    unsafe {
        let request = asked.Request()?;
        let response = if text(|address| request.Uri(address))? == PAGE_ADDRESS {
            let page = SHCreateMemStream(Some(PAGE.as_bytes()));
            maker.CreateWebResourceResponse(
                page.as_ref(),
                200,
                w!("OK"),
                &HSTRING::from(HEADERS),
            )?
        } else {
            maker.CreateWebResourceResponse(None, 404, w!("Not Found"), w!(""))?
        };
        asked.SetResponse(&response)
    }
}

/// The player, if anyone still listens to it.
pub(super) fn live(stage: &Weak<Stage>) -> Option<Rc<Stage>> {
    stage.upgrade().filter(|stage| stage.is_live())
}

pub(super) fn flag(read: impl FnOnce(*mut BOOL) -> Result<()>) -> Result<bool> {
    let mut value = BOOL::default();
    read(&mut value)?;
    Ok(value.as_bool())
}
