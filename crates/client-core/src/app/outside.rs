//! The pages the client may hand to the system browser by itself, all written
//! here: nothing of a message nor of a server is ever in one of them (F427).

use super::about::REPOSITORY;

/// Page opened outside the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutsidePage {
    /// What YouTube learns and what Disvoice keeps (`docs/CONFIDENTIALITE.md`).
    Privacy,
    /// Terms of YouTube.
    YoutubeTerms,
    /// Privacy policy of Google, which covers YouTube.
    GooglePrivacy,
    /// Where the web component of this system comes from (F538).
    WebComponent,
}

impl OutsidePage {
    /// Its address.
    pub fn address(self) -> &'static str {
        match self {
            Self::Privacy => {
                "https://github.com/smbpunt/disvoice/blob/main/docs/CONFIDENTIALITE.md"
            }
            Self::YoutubeTerms => "https://www.youtube.com/t/terms",
            Self::GooglePrivacy => "https://policies.google.com/privacy",
            Self::WebComponent if cfg!(target_os = "windows") => {
                "https://developer.microsoft.com/microsoft-edge/webview2/"
            }
            // Part of the system, or none at all: nothing to install.
            Self::WebComponent => REPOSITORY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F531: the page the agreement refers to is the one of this repository,
    /// and it names the same terms and policy.
    #[test]
    fn the_privacy_page_is_ours_and_names_the_same_pages() {
        let path = OutsidePage::Privacy.address().strip_prefix(REPOSITORY);
        let path = path.and_then(|path| path.strip_prefix("/blob/main/"));
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let page = std::fs::read_to_string(root.join(path.unwrap())).unwrap();
        for named in [OutsidePage::YoutubeTerms, OutsidePage::GooglePrivacy] {
            assert!(
                page.contains(&format!("({})", named.address())),
                "{named:?}"
            );
        }
    }
}
