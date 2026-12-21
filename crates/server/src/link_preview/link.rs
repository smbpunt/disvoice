//! The link of a message, normalized (F417, F418): the address the card
//! opens and the real host it shows derive from the link written in the
//! message only, never from an address read in a page.

use disvoice_protocol::{ChannelFormatting, PreviewAddress, PreviewHost, PreviewUrl};
use url::{Host, Url};

/// The link a message may have a preview of (F382): its first `http` or
/// `https` link outside code, by the function of `crates/text` the client
/// uses too; in a place whose formatting is disabled there is no code
/// (F200), so it is the first link of the text.
pub(crate) fn first_link_of(body: &str, formatting: ChannelFormatting) -> Option<PreviewUrl> {
    let document = match formatting {
        ChannelFormatting::Enabled => disvoice_text::parse(body),
        ChannelFormatting::Disabled => disvoice_text::plain(body),
    };
    let link = disvoice_text::first_link(&document)?;
    PreviewUrl::new(link.url).ok()
}

/// A link of a message whose preview can be built: `http` or `https`,
/// with a host and without credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    url: PreviewUrl,
    address: PreviewAddress,
    host: PreviewHost,
    target: Url,
}

impl Link {
    /// Normalizes the link written in the message, by the rules of the Web
    /// (`url`): host in ASCII (`xn--` for a name with accents), special
    /// characters encoded in `%`, default port removed, final dot of the
    /// host removed. `None` for another scheme, a link with credentials
    /// (`user@`, `user:password@`), or one the protocol types refuse.
    pub(crate) fn new(url: PreviewUrl) -> Option<Self> {
        let mut target = Url::parse(url.as_str()).ok()?;
        let credentials = !target.username().is_empty() || target.password().is_some();
        if !matches!(target.scheme(), "http" | "https") || credentials {
            return None;
        }
        let host = match target.host()? {
            Host::Domain(name) => name.strip_suffix('.').unwrap_or(name).to_owned(),
            Host::Ipv4(address) => address.to_string(),
            Host::Ipv6(address) => format!("[{address}]"),
        };
        if target.host_str() != Some(host.as_str()) {
            target.set_host(Some(&host)).ok()?;
        }
        let address = PreviewAddress::new(target.as_str()).ok()?;
        let host = PreviewHost::new(host).ok()?;
        Some(Self {
            url,
            address,
            host,
            target,
        })
    }

    /// The link as written in the message.
    pub(crate) fn url(&self) -> &PreviewUrl {
        &self.url
    }

    /// The normalized address, shown and opened by the card (F387, F417).
    pub(crate) fn address(&self) -> &PreviewAddress {
        &self.address
    }

    /// The real host of the link, shown on the card (F418).
    pub(crate) fn host(&self) -> &PreviewHost {
        &self.host
    }

    /// The normalized address, parsed: what `outbound/` loads for a page.
    pub(crate) fn target(&self) -> &Url {
        &self.target
    }

    /// The preview of this link with this content: its link, address and
    /// host come from the message only. The server builds it from what it
    /// stored (`stored::StoredPreview::link_preview`); the tests of the
    /// reading build it here.
    #[cfg(test)]
    pub(crate) fn into_preview(
        self,
        content: disvoice_protocol::PreviewContent,
    ) -> Option<disvoice_protocol::LinkPreview> {
        disvoice_protocol::LinkPreview::new(self.url, self.address, self.host, content).ok()
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{PreviewContent, PreviewTitle};

    use super::*;

    fn link(raw: &str) -> Option<Link> {
        Link::new(PreviewUrl::new(raw).unwrap())
    }

    fn address(raw: &str) -> String {
        link(raw).unwrap().address().as_str().to_owned()
    }

    fn host(raw: &str) -> String {
        link(raw).unwrap().host().as_str().to_owned()
    }

    #[test]
    fn the_first_link_outside_code_unless_formatting_is_disabled() {
        let body = "`https://code.example/` puis https://a.example/x et https://b.example/";
        let first = |formatting| first_link_of(body, formatting).map(|url| url.as_str().to_owned());
        assert_eq!(
            first(ChannelFormatting::Enabled).as_deref(),
            Some("https://a.example/x")
        );
        assert_eq!(
            first(ChannelFormatting::Disabled).as_deref(),
            Some("https://code.example/")
        );
        assert_eq!(
            first_link_of("pas de lien", ChannelFormatting::Enabled),
            None
        );
    }

    #[test]
    fn a_link_with_an_rlo_gives_an_address_without_it() {
        let raw = "https://example.com/report\u{202E}fdp.exe";
        let link = link(raw).unwrap();
        assert_eq!(
            link.address().as_str(),
            "https://example.com/report%E2%80%AEfdp.exe"
        );
        assert!(
            link.address()
                .as_str()
                .bytes()
                .all(|b| b.is_ascii_graphic())
        );
        assert_eq!(link.url().as_str(), raw);
        // In the host, the same character makes the link invalid.
        assert_eq!(self::link("https://exa\u{202E}mple.com/"), None);
    }

    #[test]
    fn a_look_alike_name_is_shown_in_punycode() {
        // `pаypal.com` with a Cyrillic "а".
        let host = host("https://p\u{0430}ypal.com/login");
        assert!(host.starts_with("xn--"), "{host}");
        assert!(host.is_ascii());
        assert_eq!(self::host("https://café.example/"), "xn--caf-dma.example");
    }

    #[test]
    fn the_host_is_lowercase_without_final_dot_nor_port() {
        assert_eq!(host("HTTPS://Evil.EXAMPLE./a"), "evil.example");
        assert_eq!(address("HTTPS://Evil.EXAMPLE./a"), "https://evil.example/a");
        assert_eq!(address("http://example.com:80/"), "http://example.com/");
        assert_eq!(host("http://example.com:8080/"), "example.com");
        assert_eq!(
            address("http://example.com:8080/"),
            "http://example.com:8080/"
        );
        assert_eq!(host("http://[2001:DB8::1]/"), "[2001:db8::1]");
        assert_eq!(host("http://0x7f.1/"), "127.0.0.1");
    }

    #[test]
    fn special_characters_are_encoded() {
        assert_eq!(
            address("https://example.com/é`{}?q=é\"<>#fr\"ag`"),
            "https://example.com/%C3%A9%60%7B%7D?q=%C3%A9%22%3C%3E#fr%22ag%60"
        );
        assert_eq!(address("https://example.com"), "https://example.com/");
    }

    #[test]
    fn links_with_credentials_or_another_scheme_are_refused() {
        for raw in [
            "https://user@example.com/",
            "https://user:secret@example.com/",
            "https://:secret@example.com/",
            "http://",
            "https://exa%00mple.com/",
            "https://a.com../",
        ] {
            let parsed = PreviewUrl::new(raw).ok().and_then(Link::new);
            assert_eq!(parsed, None, "{raw}");
        }
    }

    #[test]
    fn the_preview_takes_its_link_from_the_message_only() {
        let raw = "https://evil.example/Pay\u{202E}Pal";
        let content = PreviewContent::Page {
            site_name: None,
            title: PreviewTitle::new("PayPal").unwrap(),
            description: None,
            thumbnail: None,
        };
        let preview = link(raw).unwrap().into_preview(content).unwrap();
        assert_eq!(preview.url().as_str().as_bytes(), raw.as_bytes());
        assert_eq!(
            preview.address().as_str(),
            "https://evil.example/Pay%E2%80%AEPal"
        );
        assert_eq!(preview.host().as_str(), "evil.example");
    }
}
