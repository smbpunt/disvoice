//! The YouTube player in the web component of the system (F530, F537, F538):
//! the [`PlayerHost`] of each one.
//!
//! - macOS: a `WKWebView` beside GPUI's view, in its window (`macos/`).
//! - Windows: WebView2, child of GPUI's window (`windows/`).
//! - Other systems: no player ([`PlayerError::Missing`]).
//!
//! What does not depend on the system is written once, without a system call:
//! our page (`page.html`), what it is told ([`script`]), which addresses it
//! may open ([`address`]), and what is made of its messages ([`link`]).
//!
//! The page holds YouTube, so it is treated as hostile (F537): one address
//! for the page itself, YouTube alone in its frames, no new window, one
//! channel of bounded messages, nothing kept on disk, no camera, microphone,
//! file or download.
//!
//! [`PlayerHost`]: disvoice_client_core::player::PlayerHost
//! [`PlayerError::Missing`]: disvoice_client_core::player::PlayerError::Missing

#[cfg(any(target_os = "macos", windows, test))]
mod address;
#[cfg(any(target_os = "macos", windows, test))]
mod link;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", windows, test))]
mod script;
// Also compiled in tests everywhere, to check that it refuses.
#[cfg(any(test, not(any(target_os = "macos", windows))))]
mod unavailable;
#[cfg(windows)]
mod windows;
// Also compiled in tests everywhere: no system call in it.
#[cfg(any(windows, test))]
mod windows_rules;

#[cfg(windows)]
use self::windows as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(any(target_os = "macos", windows)))]
use unavailable as imp;

pub use imp::{SystemPlayer, SystemPlayerHost};

/// Our page, whole: it loads nothing before it is told which video.
#[cfg(any(target_os = "macos", windows, test))]
const PAGE: &str = include_str!("page.html");

/// Makes room for a player; first line of `main`, before GPUI starts.
///
/// On Windows, GPUI would draw over the player: this chooses its other way of
/// drawing, for the whole client. It also removes, without waiting, what the
/// player of a client that stopped too soon left on the disk (F537). Nothing
/// to do elsewhere.
pub fn prepare() {
    #[cfg(windows)]
    windows::prepare();
}

#[cfg(test)]
mod tests {
    use super::PAGE;

    /// F537: our page may only load the player of YouTube, from its site.
    #[test]
    fn the_page_opens_youtube_and_nothing_else() {
        let policy = PAGE.split("Content-Security-Policy\" content=\"").nth(1);
        let policy = policy.unwrap().split('"').next().unwrap();
        assert_eq!(
            policy,
            "default-src 'none'; \
             script-src 'nonce-disvoice' https://www.youtube.com; \
             style-src 'nonce-disvoice'; \
             frame-src https://www.youtube.com; \
             base-uri 'none'; form-action 'none'"
        );
        for (at, _) in PAGE.match_indices("://") {
            let site = &PAGE[at..];
            assert!(site.starts_with("://www.youtube.com"), "{:.40}", site);
        }
    }

    /// F531, F532: nothing of YouTube before the video is given, and its own
    /// controls stay, never started by the page itself.
    #[test]
    fn the_page_waits_for_the_video_and_keeps_the_controls() {
        assert_eq!(PAGE.matches("iframe_api").count(), 1);
        let open = PAGE.find("open: function").unwrap();
        assert!(PAGE.find("iframe_api").unwrap() > open);
        assert!(!PAGE.contains("dv.open"));
        assert!(PAGE.contains("autoplay: 0, controls: 1"));
    }

    /// F526: the volume is set at the opening and nowhere else, before the
    /// player takes orders; each sample says it.
    #[test]
    fn the_page_sets_the_volume_once_and_says_it() {
        assert_eq!(PAGE.matches("setVolume").count(), 1);
        assert!(PAGE.find("setVolume").unwrap() < PAGE.find("ready = true").unwrap());
        assert!(PAGE.contains(r#"v: read("getVolume"), m: read("isMuted", "boolean")"#));
    }
}
