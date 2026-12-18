//! Icons of the sites of profile links (F295), drawn for Disvoice: plain
//! generic shapes (branches, a screen, a camera…), one colour, no brand
//! logo. Embedded in the binary like the other icons ([`crate::icons`]).

use disvoice_client_core::app::LinkSite;

const GITHUB: &str = "sites/github.svg";
const GITLAB: &str = "sites/gitlab.svg";
const TWITCH: &str = "sites/twitch.svg";
const YOUTUBE: &str = "sites/youtube.svg";
const X: &str = "sites/x.svg";
const BLUESKY: &str = "sites/bluesky.svg";
const INSTAGRAM: &str = "sites/instagram.svg";
const TIKTOK: &str = "sites/tiktok.svg";
const STEAM: &str = "sites/steam.svg";
const REDDIT: &str = "sites/reddit.svg";
const LINKEDIN: &str = "sites/linkedin.svg";

/// Embedded files, by path.
pub(crate) const EMBEDDED: [(&str, &[u8]); 11] = [
    (GITHUB, include_bytes!("../assets/icons/sites/github.svg")),
    (GITLAB, include_bytes!("../assets/icons/sites/gitlab.svg")),
    (TWITCH, include_bytes!("../assets/icons/sites/twitch.svg")),
    (YOUTUBE, include_bytes!("../assets/icons/sites/youtube.svg")),
    (X, include_bytes!("../assets/icons/sites/x.svg")),
    (BLUESKY, include_bytes!("../assets/icons/sites/bluesky.svg")),
    (
        INSTAGRAM,
        include_bytes!("../assets/icons/sites/instagram.svg"),
    ),
    (TIKTOK, include_bytes!("../assets/icons/sites/tiktok.svg")),
    (STEAM, include_bytes!("../assets/icons/sites/steam.svg")),
    (REDDIT, include_bytes!("../assets/icons/sites/reddit.svg")),
    (
        LINKEDIN,
        include_bytes!("../assets/icons/sites/linkedin.svg"),
    ),
];

/// Path of the icon of `site`, for `gpui::svg`.
pub(crate) fn site(site: LinkSite) -> &'static str {
    match site {
        LinkSite::Github => GITHUB,
        LinkSite::Gitlab => GITLAB,
        LinkSite::Twitch => TWITCH,
        LinkSite::Youtube => YOUTUBE,
        LinkSite::X => X,
        LinkSite::Bluesky => BLUESKY,
        LinkSite::Instagram => INSTAGRAM,
        LinkSite::Tiktok => TIKTOK,
        LinkSite::Steam => STEAM,
        LinkSite::Reddit => REDDIT,
        LinkSite::Linkedin => LINKEDIN,
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use gpui::AssetSource as _;

    use super::*;
    use crate::icons::Assets;

    const SITES: [LinkSite; 11] = [
        LinkSite::Github,
        LinkSite::Gitlab,
        LinkSite::Twitch,
        LinkSite::Youtube,
        LinkSite::X,
        LinkSite::Bluesky,
        LinkSite::Instagram,
        LinkSite::Tiktok,
        LinkSite::Steam,
        LinkSite::Reddit,
        LinkSite::Linkedin,
    ];

    /// F295: each site has its own icon, loaded from the binary, an SVG
    /// drawn in the current colour; every embedded site icon is used.
    #[test]
    fn each_link_site_has_its_own_icon() {
        let mut paths = SITES.map(site).to_vec();
        for path in &paths {
            let loaded = Assets.load(path).expect("loading").expect(path);
            assert!(matches!(loaded, Cow::Borrowed(_)), "{path} read elsewhere");
            let text = std::str::from_utf8(&loaded).expect("text");
            assert!(text.trim_start().starts_with("<svg"), "{path}");
            assert!(text.contains("viewBox=\"0 0 24 24\""), "{path}");
            assert!(text.contains("currentColor"), "{path}");
        }
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), SITES.len());
        assert_eq!(Assets.list("sites/").expect("list").len(), EMBEDDED.len());
        let mut drawings = EMBEDDED.map(|(_, bytes)| bytes).to_vec();
        drawings.sort_unstable();
        drawings.dedup();
        assert_eq!(drawings.len(), SITES.len());
    }
}
