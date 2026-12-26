//! The YouTube player in the web component of the system (F530, F537, F538):
//! the [`PlayerHost`] of each one.
//!
//! - macOS: a `WKWebView` beside GPUI's view, in its window (`macos/`).
//! - Other systems: no player ([`PlayerError::Missing`]); the one of Windows
//!   comes with T210.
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

#[cfg(any(target_os = "macos", test))]
mod address;
#[cfg(any(target_os = "macos", test))]
mod link;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", test))]
mod script;
// Also compiled in tests everywhere, to check that it refuses.
#[cfg(any(test, not(target_os = "macos")))]
mod unavailable;

#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(target_os = "macos"))]
use unavailable as imp;

pub use imp::{SystemPlayer, SystemPlayerHost};

/// Our page, whole: it loads nothing before it is told which video.
#[cfg(any(target_os = "macos", test))]
const PAGE: &str = include_str!("page.html");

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
}
