//! Starts WebView2: is it there, then its browser, then a private web view in
//! the window. Each step answers later, from the loop of the interface.

use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use disvoice_client_core::player::PlayerError;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, GetAvailableCoreWebView2BrowserVersionString,
    ICoreWebView2Controller, ICoreWebView2Environment, ICoreWebView2Environment10,
    ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    CoTaskMemPWSTR, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows::core::{Error, HSTRING, Interface as _, PCWSTR, PWSTR, Result};

use super::super::windows_rules::{is_recent_enough, oldest_version};
use super::folder::DataFolder;
use super::guard;
use super::stage::{Browser, Stage};

/// "Watch" was the click: the sound needs no other one in the page.
const SOUND_WITHOUT_CLICK: &str = "--autoplay-policy=no-user-gesture-required";

/// Which WebView2, and what it is started with.
pub(super) struct Component {
    /// Folder of its programs; that of the system if `None`.
    programs: Option<PathBuf>,
    arguments: String,
}

impl Component {
    /// The one of the system, kept up to date by Windows.
    pub(super) fn of_the_system() -> Self {
        Self {
            programs: None,
            arguments: SOUND_WITHOUT_CLICK.to_owned(),
        }
    }

    /// Cut from the network, for the tests: YouTube is never contacted. With a
    /// camera and a microphone made up, so that refusing them means something.
    #[cfg(test)]
    pub(super) fn without_network() -> Self {
        Self {
            programs: None,
            arguments: format!(
                "{SOUND_WITHOUT_CLICK} --use-fake-device-for-media-stream \
                 --host-resolver-rules=\"MAP * ~NOTFOUND\""
            ),
        }
    }

    /// One that would be in this folder.
    #[cfg(test)]
    pub(super) fn in_folder(programs: PathBuf) -> Self {
        Self {
            programs: Some(programs),
            arguments: String::new(),
        }
    }

    /// Is it there, and recent enough? Starts nothing.
    pub(super) fn check(&self) -> std::result::Result<(), PlayerError> {
        let programs = self.programs();
        let version = text(|version| {
            // SAFETY: a text ending with 0 that lives through the call, and a
            // place for the answer, which `text` frees.
            unsafe { GetAvailableCoreWebView2BrowserVersionString(or_null(&programs), version) }
        })
        .map_err(refused)?;
        if version.is_empty() {
            return Err(PlayerError::Missing);
        }
        if !is_recent_enough(&version) {
            return Err(PlayerError::Failed(format!("version {version} is too old")));
        }
        Ok(())
    }

    /// Starts it on this stage. What fails later is said by the player.
    pub(super) fn start(
        &self,
        stage: &Rc<Stage>,
        folder: &Rc<DataFolder>,
    ) -> std::result::Result<(), PlayerError> {
        let programs = self.programs();
        let data = HSTRING::from(folder.path());
        let (stage, kept) = (Rc::downgrade(stage), Rc::clone(folder));
        let started = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |result, environment| {
                let asked = result.and_then(|()| ask_web_view(&stage, &kept, environment));
                report(&stage, "the browser did not start", asked);
                Ok(())
            },
        ));
        // SAFETY: texts ending with 0 that live through the call, and objects
        // that the component keeps for as long as it needs them.
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                or_null(&programs),
                &data,
                &self.options(),
                &started,
            )
        }
        .map_err(refused)
    }

    fn programs(&self) -> Option<HSTRING> {
        self.programs
            .as_deref()
            .map(|programs: &Path| HSTRING::from(programs))
    }

    fn options(&self) -> ICoreWebView2EnvironmentOptions {
        let options = CoreWebView2EnvironmentOptions::default();
        // SAFETY: plain settings of an object just created, seen by us alone.
        unsafe {
            options.set_additional_browser_arguments(self.arguments.clone());
            // Not the version our bindings were made for, the default.
            options.set_target_compatible_browser_version(oldest_version());
            // Its breakdowns stay in the folder, removed with it, instead of
            // being sent to Microsoft.
            options.set_is_custom_crash_reporting_enabled(true);
        }
        options.into()
    }
}

/// The browser is there: asks for a web view in the window.
fn ask_web_view(
    stage: &Weak<Stage>,
    folder: &Rc<DataFolder>,
    environment: Option<ICoreWebView2Environment>,
) -> Result<()> {
    // Closed meanwhile: the browser ends with its last reference.
    let Some(live) = stage.upgrade().filter(|stage| stage.is_live()) else {
        return Ok(());
    };
    let environment = environment.ok_or_else(Error::empty)?;
    let maker: ICoreWebView2Environment10 = environment.cast()?;
    let (stage, kept) = (Weak::clone(stage), Rc::clone(folder));
    let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |result, controller| {
            let seated =
                result.and_then(|()| receive_web_view(&stage, &kept, &environment, controller));
            report(&stage, "no web view", seated);
            Ok(())
        },
    ));
    // SAFETY: plain calls on the thread of the interface, with a window alive
    // as long as the stage, and an object that the component keeps.
    unsafe {
        let options = maker.CreateCoreWebView2ControllerOptions()?;
        // F537: cookies, cache and storage in memory.
        options.SetIsInPrivateModeEnabled(true)?;
        maker.CreateCoreWebView2ControllerWithOptions(live.window(), &options, &made)
    }
}

/// The web view is there: refuses all it must, then opens our page.
fn receive_web_view(
    stage: &Weak<Stage>,
    folder: &DataFolder,
    environment: &ICoreWebView2Environment,
    controller: Option<ICoreWebView2Controller>,
) -> Result<()> {
    let controller = controller.ok_or_else(Error::empty)?;
    let opened = open_page(stage, folder, environment, &controller);
    // Closed meanwhile, or not all is refused: nothing stays open.
    if !matches!(opened, Ok(true)) {
        // SAFETY: plain call on the thread of the web view.
        let _ = unsafe { controller.Close() };
    }
    opened.map(|_| ())
}

/// Opens our page in this web view; `false` if the player was closed
/// meanwhile.
fn open_page(
    stage: &Weak<Stage>,
    folder: &DataFolder,
    environment: &ICoreWebView2Environment,
    controller: &ICoreWebView2Controller,
) -> Result<bool> {
    // SAFETY: plain calls on the thread of the web view; the number is written
    // in a local value.
    let web = unsafe {
        let web = controller.CoreWebView2()?;
        let mut process = 0;
        web.BrowserProcessId(&mut process)?;
        folder.written_by(process);
        web
    };
    let Some(live) = stage.upgrade().filter(|stage| stage.is_live()) else {
        return Ok(false);
    };
    let browser = Browser {
        controller: controller.clone(),
        web,
    };
    guard::set(stage, environment, &browser)?;
    live.seat(browser.clone());
    guard::open_page(&browser.web)?;
    Ok(true)
}

fn report(stage: &Weak<Stage>, what: &str, result: Result<()>) {
    if let (Err(error), Some(stage)) = (result, stage.upgrade()) {
        stage.lost(&format!("{what}: {error}"));
    }
}

fn refused(error: Error) -> PlayerError {
    let absent = [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND];
    if absent.iter().any(|code| error.code() == code.to_hresult()) {
        PlayerError::Missing
    } else {
        PlayerError::Failed(error.to_string())
    }
}

/// This text for the system, or none.
fn or_null(text: &Option<HSTRING>) -> PCWSTR {
    text.as_ref()
        .map_or(PCWSTR::null(), |text| PCWSTR(text.as_ptr()))
}

/// A text that the component gives, and leaves us to free.
pub(super) fn text(ask: impl FnOnce(*mut PWSTR) -> Result<()>) -> Result<String> {
    let mut given = PWSTR::null();
    ask(&mut given)?;
    Ok(CoTaskMemPWSTR::from(given).to_string())
}
