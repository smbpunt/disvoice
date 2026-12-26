//! The addresses that the page and its frames want to open, each judged by
//! [`PageLink`](super::super::link::PageLink) before it opens (F537).

use std::rc::Weak;
use std::time::Instant;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2_4, ICoreWebView2Frame2, ICoreWebView2NavigationStartingEventArgs,
};
use webview2_com::{
    FrameCreatedEventHandler, FrameNavigationStartingEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler,
};
use windows::core::{Interface as _, Result};

use super::super::address::Verdict;
use super::super::windows_rules::FrameClicks;
use super::guard::{flag, live};
use super::stage::Stage;
use super::start::text;

/// What wants to open in place of our page, or in a window.
pub(super) fn judge_the_page(stage: &Weak<Stage>, web: &ICoreWebView2) -> Result<()> {
    let weak = Weak::clone(stage);
    let page = NavigationStartingEventHandler::create(Box::new(move |_, asked| {
        let Some(asked) = asked else { return Ok(()) };
        judged(&weak, &asked, |stage, opening| {
            let clicked = opening.by_person && !opening.redirected;
            stage.link().page(Instant::now(), &opening.address, clicked)
        })
    }));
    let weak = Weak::clone(stage);
    let window = NewWindowRequestedEventHandler::create(Box::new(move |_, asked| {
        let Some(asked) = asked else { return Ok(()) };
        // Never a window, and the page is told so.
        // SAFETY: a live question, answered at once.
        let address = unsafe {
            asked.SetHandled(true)?;
            if !flag(|by_person| asked.IsUserInitiated(by_person))? {
                return Ok(());
            }
            text(|address| asked.Uri(address))?
        };
        if let Some(stage) = live(&weak)
            && stage.link().window(Instant::now(), &address) == Verdict::Browse
        {
            stage.browse(&address);
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: objects that the web view keeps.
    unsafe {
        web.add_NavigationStarting(&page, &mut token)?;
        web.add_NewWindowRequested(&window, &mut token)
    }
}

/// What wants to open in the frames.
pub(super) fn judge_the_frames(stage: &Weak<Stage>, web: &ICoreWebView2) -> Result<()> {
    // Every frame, however deep. A link that the handler below has stopped
    // stays so, whichever of the two is called first.
    let weak = Weak::clone(stage);
    let any = NavigationStartingEventHandler::create(Box::new(move |_, asked| {
        let Some(asked) = asked else { return Ok(()) };
        // SAFETY: plain reading of a live question.
        if flag(|stopped| unsafe { asked.Cancel(stopped) })? {
            return Ok(());
        }
        judged(&weak, &asked, |stage, opening| {
            stage.link().frame(Instant::now(), &opening.address, false)
        })
    }));
    // The frames of our page, that is, the player: a link clicked there would
    // take its place. Those of the advertisements, deeper, ask for a window.
    let weak = Weak::clone(stage);
    let created = FrameCreatedEventHandler::create(Box::new(move |_, created| {
        let Some(created) = created else {
            return Ok(());
        };
        let (weak, clicks) = (Weak::clone(&weak), FrameClicks::default());
        let own = FrameNavigationStartingEventHandler::create(Box::new(move |_, asked| {
            let Some(asked) = asked else { return Ok(()) };
            let opening = Opening::read(&asked)?;
            println!(
                "DIAG own {} {} {}",
                opening.address, opening.by_person, opening.redirected
            );
            if clicks.is_link(&opening.address, opening.by_person, opening.redirected) {
                judged(&weak, &asked, |stage, opening| {
                    stage.link().frame(Instant::now(), &opening.address, true)
                })?;
            }
            Ok(())
        }));
        let mut token = 0;
        // SAFETY: a live frame, which keeps the object.
        unsafe {
            let frame: ICoreWebView2Frame2 = created.Frame()?.cast()?;
            frame.add_NavigationStarting(&own, &mut token)
        }
    }));
    let mut token = 0;
    // SAFETY: objects that the web view keeps.
    unsafe {
        web.add_FrameNavigationStarting(&any, &mut token)?;
        web.cast::<ICoreWebView2_4>()?
            .add_FrameCreated(&created, &mut token)
    }
}

/// An address about to open.
struct Opening {
    address: String,
    /// Within seconds of a click or of a key in the page.
    by_person: bool,
    redirected: bool,
}

impl Opening {
    fn read(asked: &ICoreWebView2NavigationStartingEventArgs) -> Result<Self> {
        // SAFETY: plain readings of a live question.
        unsafe {
            Ok(Self {
                address: text(|address| asked.Uri(address))?,
                by_person: flag(|by_person| asked.IsUserInitiated(by_person))?,
                redirected: flag(|redirected| asked.IsRedirected(redirected))?,
            })
        }
    }
}

/// Stops this opening, unless the judgement lets it load.
fn judged(
    stage: &Weak<Stage>,
    asked: &ICoreWebView2NavigationStartingEventArgs,
    judge: impl FnOnce(&Stage, &Opening) -> Verdict,
) -> Result<()> {
    // Refused first: an address that cannot be read opens nowhere.
    // SAFETY: a live question, answered at once.
    unsafe { asked.SetCancel(true)? };
    let opening = Opening::read(asked)?;
    println!("DIAG judged {} {}", opening.address, opening.by_person);
    let Some(stage) = live(stage) else {
        return Ok(());
    };
    match judge(&stage, &opening) {
        // SAFETY: as above.
        Verdict::Load => unsafe { asked.SetCancel(false) },
        Verdict::Browse => {
            stage.browse(&opening.address);
            Ok(())
        }
        Verdict::Refuse => Ok(()),
    }
}
