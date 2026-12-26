//! What the web view asks of us (F537): its messages, the addresses it wants
//! to open, a window, the camera. A question left out here is one that the
//! system refuses by itself: files to choose, dialog boxes, downloads.

use std::time::Instant;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationType, WKPermissionDecision, WKScriptMessage,
    WKScriptMessageHandler, WKSecurityOrigin, WKUIDelegate, WKUserContentController, WKWebView,
    WKWebViewConfiguration, WKWindowFeatures,
};

use super::super::address::Verdict;
use super::super::link::PageLink;
use super::run;

/// Name of the only channel of the page.
pub(super) const CHANNEL: &str = "disvoice";

/// Longest message copied out of the web view, in UTF-16 units: no more is
/// ever read.
const MAX_MESSAGE: usize = 4096;

define_class!(
    // SAFETY: `NSObject` has no subclassing requirement, and the class has no
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PageLink]
    pub(super) struct Delegate;

    // SAFETY: no requirement of its own.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signature is that of the protocol.
    unsafe impl WKScriptMessageHandler for Delegate {
        // SAFETY: called by WebKit on the main thread with live objects.
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        unsafe fn received(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: plain readings of a live message.
            let (ours, body, web) = unsafe {
                let ours = message.frameInfo().isMainFrame();
                (ours, message.body(), message.webView())
            };
            // The frame of YouTube sees the channel too: not listened to.
            if !ours {
                return;
            }
            let Ok(text) = body.downcast::<NSString>() else {
                return;
            };
            if text.length() > MAX_MESSAGE {
                return;
            }
            let answer = self.ivars().heard(Instant::now(), &text.to_string());
            if let Some((script, web)) = answer.zip(web) {
                run(&web, &script);
            }
        }
    }

    // SAFETY: the signatures are those of the protocol.
    unsafe impl WKNavigationDelegate for Delegate {
        // SAFETY: called by WebKit on the main thread with live objects; the
        // block is called exactly once, on every path.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        unsafe fn decide(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            decision: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            decision.call((self.policy(action),));
        }

        // SAFETY: called by WebKit on the main thread with live objects.
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        unsafe fn not_loaded(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.ivars()
                .lost(&format!("not loaded, error {}", error.code()));
        }

        // SAFETY: called by WebKit on the main thread with live objects.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        unsafe fn ended(&self, _: &WKWebView) {
            self.ivars().lost("its process ended");
        }
    }

    // SAFETY: the signatures are those of the protocol.
    unsafe impl WKUIDelegate for Delegate {
        /// Never a window: a link clicked goes to the browser.
        // SAFETY: called by WebKit on the main thread with live objects; nil
        // is a valid answer.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        unsafe fn window(
            &self,
            _: &WKWebView,
            _: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            if let Some((url, address)) = address_of(action)
                && self.ivars().window(Instant::now(), &address) == Verdict::Browse
            {
                browse(&url);
            }
            None
        }

        /// Without this answer, macOS would ask the person.
        // SAFETY: called by WebKit on the main thread with live objects; the
        // block is called exactly once.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        unsafe fn capture(
            &self,
            _: &WKWebView,
            _: &WKSecurityOrigin,
            _: &WKFrameInfo,
            _: WKMediaCaptureType,
            decision: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            decision.call((WKPermissionDecision::Deny,));
        }
    }
);

impl Delegate {
    pub(super) fn new(main_thread: MainThreadMarker, link: PageLink) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(link);
        // SAFETY: `init` of `NSObject`, on an allocated instance whose ivars
        // are set.
        unsafe { msg_send![super(this), init] }
    }

    fn policy(&self, action: &WKNavigationAction) -> WKNavigationActionPolicy {
        // SAFETY: plain readings of a live action, on the main thread.
        let (target, kind) = unsafe {
            let target = action.targetFrame().map(|frame| frame.isMainFrame());
            (target, action.navigationType())
        };
        let Some((url, address)) = address_of(action).filter(|_| !downloads(action)) else {
            return WKNavigationActionPolicy::Cancel;
        };
        let (link, now) = (self.ivars(), Instant::now());
        let clicked = kind == WKNavigationType::LinkActivated;
        let verdict = match target {
            Some(true) => link.page(now, &address, clicked),
            Some(false) => link.frame(now, &address, clicked),
            // WebKit then asks for the window, which `window` refuses, but
            // not without a click.
            None => Verdict::Load,
        };
        match verdict {
            Verdict::Load => WKNavigationActionPolicy::Allow,
            Verdict::Browse => {
                browse(&url);
                WKNavigationActionPolicy::Cancel
            }
            Verdict::Refuse => WKNavigationActionPolicy::Cancel,
        }
    }
}

/// Does the page ask for a file to keep? Before macOS 11.3, the web view has
/// no downloads, nor this question.
fn downloads(action: &WKNavigationAction) -> bool {
    // SAFETY: plain reading of a live action, which has this method (checked
    // just before).
    action.respondsToSelector(sel!(shouldPerformDownload))
        && unsafe { action.shouldPerformDownload() }
}

fn address_of(action: &WKNavigationAction) -> Option<(Retained<NSURL>, String)> {
    // SAFETY: plain reading of a live action, on the main thread.
    let url = unsafe { action.request() }.URL()?;
    let address = url.absoluteString()?.to_string();
    Some((url, address))
}

/// Opens an address already judged in the browser of the person.
fn browse(url: &NSURL) {
    if !NSWorkspace::sharedWorkspace().openURL(url) {
        tracing::warn!("page of the player: the browser did not open");
    }
}
