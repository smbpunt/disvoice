//! The player on macOS: a `WKWebView` beside gpui's view, in its window.
use std::cell::RefCell;

use anyhow::{Context as _, Result};
use async_channel::Sender;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSView, NSWindowOcclusionState};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest};
use objc2_web_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{ORIGIN, Open, PAGE};

pub struct Ivars {
    tx: Sender<String>,
    /// Addresses asked for, allowed or not.
    seen: RefCell<Vec<String>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl WKScriptMessageHandler for Delegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        unsafe fn message(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            let main = unsafe { message.frameInfo().isMainFrame() };
            let body = unsafe { message.body() };
            if let (true, Ok(text)) = (main, body.downcast::<NSString>()) {
                let _ = self.ivars().tx.try_send(text.to_string());
            }
        }
    }

    unsafe impl WKNavigationDelegate for Delegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        unsafe fn decide(&self, _: &WKWebView, action: &WKNavigationAction, answer: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            let url = unsafe { action.request().URL().and_then(|u| u.absoluteString()) }.map(|u| u.to_string()).unwrap_or_default();
            let frame = unsafe { action.targetFrame() };
            let main = frame.as_ref().is_some_and(|f| unsafe { f.isMainFrame() });
            let ok = if main { (url.starts_with(ORIGIN) || url == "about:blank") } else { frame.is_some() && (url.starts_with("https://www.youtube.com/") || url == "about:blank") };
            self.note(format!("navigation main={main} target={} allowed={ok} {}", frame.is_some(), url.chars().take(110).collect::<String>()));
            answer.call((if ok { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
        }
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        unsafe fn died(&self, _: &WKWebView) { self.note("web content process ended".into()); }
    }

    unsafe impl WKUIDelegate for Delegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        unsafe fn popup(&self, _: &WKWebView, _: &WKWebViewConfiguration, action: &WKNavigationAction, _: &WKWindowFeatures) -> Option<Retained<WKWebView>> {
            let url = unsafe { action.request().URL().and_then(|u| u.absoluteString()) }.map(|u| u.to_string()).unwrap_or_default();
            self.note(format!("popup asked {url}"));
            None
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, tx: Sender<String>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { tx, seen: RefCell::default() });
        unsafe { msg_send![super(this), init] }
    }
    fn note(&self, m: String) {
        self.ivars().seen.borrow_mut().push(m.clone());
        let _ = self.ivars().tx.try_send(serde_json::json!({"k": "host", "m": m}).to_string());
    }
}

pub struct Player {
    web: Retained<WKWebView>,
    parent: Retained<NSView>,
    store: Retained<WKWebsiteDataStore>,
    _delegate: Retained<Delegate>,
}

impl Player {
    pub fn open(window: &gpui::Window, o: &Open, tx: Sender<String>) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("main thread")?;
        let RawWindowHandle::AppKit(h) = HasWindowHandle::window_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?.as_raw() else { anyhow::bail!("not AppKit") };
        // SAFETY: gpui's live view, on the main thread.
        let parent: Retained<NSView> = unsafe { Retained::retain(h.ns_view.as_ptr().cast()) }.context("view")?;
        unsafe {
            let conf = WKWebViewConfiguration::new(mtm);
            let store = WKWebsiteDataStore::nonPersistentDataStore(mtm);
            conf.setWebsiteDataStore(&store);
            conf.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None);
            conf.setAllowsAirPlayForMediaPlayback(false);
            if o.awake { conf.preferences().setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::None); }
            let delegate = Delegate::new(mtm, tx);
            conf.userContentController().addScriptMessageHandler_name(ProtocolObject::from_ref(&*delegate), &NSString::from_str("dv"));
            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), NSRect::new(NSPoint::new(0., 0.), NSSize::new(320., 200.)), &conf);
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            parent.addSubview(&web);
            let mut page = PAGE.replace("send({ k: \"loaded\" });", &format!("send({{ k: \"loaded\" }}); boot({});", o.boot()));
            if o.no_referrer { page = page.replace("content=\"strict-origin-when-cross-origin\"", "content=\"no-referrer\"").replace("document.head.appendChild(s);", "document.head.appendChild(s); new MutationObserver(function (l) { l.forEach(function (m) { m.addedNodes.forEach(function (n) { if (n.tagName === \"IFRAME\") { n.referrerPolicy = \"no-referrer\"; n.src = n.src; } }); }); }).observe(document.body, { childList: true, subtree: true });"); }
            let page = NSString::from_str(&page);
            let url = NSURL::URLWithString(&NSString::from_str(&format!("{ORIGIN}/"))).context("url")?;
            if o.anonymous {
                web.loadHTMLString_baseURL(&page, None);
            } else if o.simulated {
                web.loadSimulatedRequest_responseHTMLString(&NSURLRequest::requestWithURL(&url), &page);
            } else {
                web.loadHTMLString_baseURL(&page, Some(&url));
            }
            Ok(Self { web, parent, store, _delegate: delegate })
        }
    }

    /// Points, from the top left of the window.
    pub fn set_frame(&self, x: f64, y: f64, w: f64, h: f64, _scale: f64) {
        let bounds = self.parent.bounds();
        let y = if self.parent.isFlipped() { y } else { bounds.size.height - y - h };
        self.web.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
    }

    pub fn eval(&self, js: &str) {
        unsafe { self.web.evaluateJavaScript_completionHandler(&NSString::from_str(js), None::<&RcBlock<dyn Fn(*mut AnyObject, *mut objc2_foundation::NSError)>>.map(|b| &**b)) }
    }

    pub fn set_visible(&self, on: bool) { self.web.setHidden(!on); }

    pub fn focus_player(&self) { if let Some(w) = self.parent.window() { w.makeFirstResponder(Some(&self.web)); } }
    pub fn focus_client(&self) { if let Some(w) = self.parent.window() { w.makeFirstResponder(Some(&self.parent)); } }

    /// Over the other windows, without taking the keyboard.
    pub fn front(&self) { if let Some(w) = self.parent.window() { w.orderFrontRegardless(); } }

    pub fn restore(&self) { if let Some(w) = self.parent.window() { w.deminiaturize(None); w.orderFrontRegardless(); } }

    pub fn facts(&self) -> String {
        let Some(w) = self.parent.window() else { return "no window".into() };
        let f = self.web.frame();
        let middle = NSPoint::new(f.origin.x + f.size.width / 2., f.origin.y + f.size.height / 2.);
        // `hitTest` takes a point of the superview.
        let hit = unsafe { self.parent.superview() }.and_then(|s| self.parent.hitTest(self.parent.convertPoint_toView(middle, Some(&s))));
        let hit_is_player = hit.is_some_and(|v| v.isDescendantOf(&self.web));
        let first = w.firstResponder();
        let first = first.map(|r| r.class().name().to_string_lossy().into_owned()).unwrap_or_default();
        format!(
            "frame={:.0},{:.0} {:.0}x{:.0} hit_is_player={hit_is_player} hidden={} seen={} first={first} gpui_accepts_first={} scale={}",
            f.origin.x, f.origin.y, f.size.width, f.size.height, self.web.isHiddenOrHasHiddenAncestor(),
            w.occlusionState().contains(NSWindowOcclusionState::Visible), self.parent.acceptsFirstResponder(), w.backingScaleFactor(),
        )
    }

    /// Measure only (private selectors): processes of this web view.
    pub fn processes(&self) -> Vec<(String, i32)> {
        let mut out = Vec::new();
        for (name, s) in [("web", sel!(_webProcessIdentifier)), ("gpu", sel!(_gpuProcessIdentifier))] {
            if self.web.respondsToSelector(s) {
                let pid: i32 = unsafe { objc2::runtime::MessageReceiver::send_message(&*self.web, s, ()) };
                out.push((name.to_string(), pid));
            }
        }
        if self.store.respondsToSelector(sel!(_networkProcessIdentifier)) {
            let pid: i32 = unsafe { msg_send![&*self.store, _networkProcessIdentifier] };
            out.push(("net".into(), pid));
        }
        out
    }

    pub fn close(self) {
        unsafe {
            self.web.stopLoading();
            self.web.configuration().userContentController().removeAllScriptMessageHandlers();
            self.web.setNavigationDelegate(None);
            self.web.setUIDelegate(None);
        }
        self.web.removeFromSuperview();
    }
}

/// Footprint in MB and processor seconds of a process; `None` once gone.
pub fn usage(pid: i32) -> Option<(f64, f64)> {
    let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, (&raw mut info).cast()) };
    // Mach ticks: 125/3 ns on Apple chips.
    (ok == 0).then(|| (info.ri_phys_footprint as f64 / 1048576., (info.ri_user_time + info.ri_system_time) as f64 * 125. / 3. / 1e9))
}

/// Seconds since the last input of a person.
pub fn idle() -> f64 {
    let out = std::process::Command::new("ioreg").args(["-c", "IOHIDSystem"]).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    text.lines().find(|l| l.contains("\"HIDIdleTime\"")).and_then(|l| l.split('=').nth(1)?.trim().parse::<f64>().ok()).unwrap_or(0.) / 1e9
}
