//! Which addresses the player may open (F537), pure logic: our page once,
//! YouTube in its frames; a link clicked goes to the browser; nothing else.

/// Who we are for YouTube, which asks for `https://` and the identifier of
/// the application (T202); the page is served under it, never fetched.
pub(super) const PAGE_ADDRESS: &str = "https://io.github.smbpunt.disvoice/";

/// Longest address given to the browser: those of advertisements are long.
const MAX_LINK: usize = 8192;

/// Sites that a frame may open, with all under them. Ours only holds the
/// first, by the policy of the page; the two others are opened by YouTube
/// inside its own frame for the advertisements, which are left alone.
const FRAME_SITES: [&str; 3] = ["youtube.com", "doubleclick.net", "googlesyndication.com"];

/// Where an address would open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// In place of our page.
    Page {
        /// Our page is not there yet.
        first: bool,
        /// By a click on a link.
        clicked: bool,
    },
    /// In a frame.
    Frame {
        /// By a click on a link.
        clicked: bool,
    },
    /// In a window of its own, by a click.
    Window,
}

/// What becomes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Opens in the player.
    Load,
    /// Opens in the browser of the person.
    Browse,
    /// Opens nowhere.
    Refuse,
}

/// Judges this address, as the web component writes it.
pub(super) fn judge(place: Place, address: &str) -> Verdict {
    let allowed = match place {
        Place::Page { first, clicked } => {
            if first && address == PAGE_ADDRESS {
                return Verdict::Load;
            }
            clicked && is_link(address)
        }
        Place::Frame { clicked: false } => {
            return if is_of_youtube(address) {
                Verdict::Load
            } else {
                Verdict::Refuse
            };
        }
        // Even one of YouTube: the player would leave its place for it.
        Place::Frame { clicked: true } => is_link(address),
        Place::Window => is_link(address),
    };
    if allowed {
        Verdict::Browse
    } else {
        Verdict::Refuse
    }
}

/// For the log: the site alone, never what was looked at on it.
pub(super) fn site_of(address: &str) -> &str {
    let host = host_of(address, "https://").or_else(|| host_of(address, "http://"));
    host.unwrap_or("no site")
}

fn is_of_youtube(address: &str) -> bool {
    // Empty frames, before their address or for the page's own use.
    if matches!(address, "about:blank" | "about:srcdoc") {
        return true;
    }
    host_of(address, "https://").is_some_and(|host| {
        FRAME_SITES.iter().any(|site| {
            host.strip_suffix(site)
                .is_some_and(|under| under.is_empty() || under.ends_with('.'))
        })
    })
}

/// A page of the web, and nothing the system would open with something else.
fn is_link(address: &str) -> bool {
    address.len() <= MAX_LINK
        && address.chars().all(|one| one.is_ascii_graphic())
        && (host_of(address, "https://").is_some() || host_of(address, "http://").is_some())
}

/// Host of an address already in its normal form; `None` for another scheme,
/// a name with a password or a port, or anything odd.
fn host_of<'a>(address: &'a str, scheme: &str) -> Option<&'a str> {
    let rest = address.strip_prefix(scheme)?;
    let host = rest.split(['/', '?', '#']).next()?;
    let plain = |one: u8| matches!(one, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-');
    (!host.is_empty() && host.bytes().all(plain)).then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: Place = Place::Page {
        first: true,
        clicked: false,
    };
    const LATER: Place = Place::Page {
        first: false,
        clicked: false,
    };
    const CLICKED: Place = Place::Page {
        first: false,
        clicked: true,
    };

    const FRAME: Place = Place::Frame { clicked: false };

    #[test]
    fn our_page_opens_once_and_nothing_takes_its_place() {
        assert_eq!(judge(FIRST, PAGE_ADDRESS), Verdict::Load);
        assert_eq!(judge(LATER, PAGE_ADDRESS), Verdict::Refuse);
        for address in [
            "about:blank",
            "file:///etc/passwd",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://io.github.smbpunt.disvoice/other",
            "https://io.github.smbpunt.disvoice.evil.example/",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(judge(FIRST, address), Verdict::Refuse, "{address}");
            assert_eq!(judge(LATER, address), Verdict::Refuse, "{address}");
        }
    }

    #[test]
    fn a_frame_only_opens_youtube() {
        for address in [
            "about:blank",
            "about:srcdoc",
            "https://www.youtube.com/embed/dQw4w9WgXcQ?autoplay=0",
            "https://youtube.com",
            "https://googleads.g.doubleclick.net/pagead/ads?x=1",
        ] {
            assert_eq!(judge(FRAME, address), Verdict::Load, "{address}");
        }
        for address in [
            "http://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://notyoutube.com/",
            "https://youtube.com.evil.example/",
            "https://evil.example/youtube.com",
            "https://evil.example?https://www.youtube.com/",
            "https://evil.example#.youtube.com",
            "https://www.youtube.com@evil.example/",
            "https://www.youtube.com:8443/",
            "https://evil.example\\.youtube.com/",
            "https:///www.youtube.com/",
            "HTTPS://evil.example/",
            "file:///etc/passwd",
            "data:text/html,<p>",
            "blob:https://www.youtube.com/1",
            PAGE_ADDRESS,
            "",
        ] {
            assert_eq!(judge(FRAME, address), Verdict::Refuse, "{address}");
        }
    }

    /// F537: a link clicked opens in the browser, never in the player.
    #[test]
    fn a_clicked_link_goes_to_the_browser() {
        let long = format!("https://a.example/{}", "a".repeat(MAX_LINK));
        for place in [CLICKED, Place::Frame { clicked: true }, Place::Window] {
            for address in [
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "http://a.example/",
            ] {
                assert_eq!(judge(place, address), Verdict::Browse, "{address}");
            }
            for address in [
                "file:///Applications/Calculator.app",
                "disvoice://join/abc",
                "ms-settings:privacy",
                "javascript:alert(1)",
                "about:blank",
                "https://a.example/ b",
                "https://a.example/\n",
                "",
                long.as_str(),
            ] {
                assert_eq!(judge(place, address), Verdict::Refuse, "{address}");
            }
        }
    }

    #[test]
    fn the_log_names_the_site_alone() {
        assert_eq!(
            site_of("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            "www.youtube.com"
        );
        assert_eq!(site_of("file:///Users/bob/secret"), "no site");
    }
}
