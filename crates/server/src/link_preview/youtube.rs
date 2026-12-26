//! YouTube links (F385, F410): the four hosts recognized, the oEmbed
//! request to a fixed address written here, and the reading of its JSON
//! answer. No address read in a page is ever asked for an oEmbed. The
//! launch of a video (F515) asks the same oEmbed, from an identifier.

use disvoice_protocol::{PreviewTitle, VideoId};
use serde_json::Value;
use url::form_urlencoded::byte_serialize;
use url::{Host, Url};

use super::link::Link;
use super::reading::{Card, Reading, Response, STATUS_OK};
use super::text::clean;

/// Hosts whose links are previewed by the oEmbed of YouTube.
const HOSTS: [&str; 4] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "youtu.be",
];

/// Host of the oEmbed, the only one a launch contacts (F381).
pub(crate) const OEMBED_HOST: &str = "www.youtube.com";

/// The fixed oEmbed address; the link is its only free parameter.
const OEMBED: &str = "https://www.youtube.com/oembed?format=json&url=";

/// Largest oEmbed answer read (F410).
pub(crate) const MAX_OEMBED_BYTES: usize = 64 * 1024;

/// Host of the thumbnails accepted, itself or as a parent domain (F410).
const THUMBNAIL_DOMAIN: &str = "ytimg.com";

/// Is this a YouTube link, whose preview comes from the oEmbed (F385)?
pub(crate) fn is_youtube(link: &Link) -> bool {
    HOSTS.contains(&link.host().as_str())
}

/// The oEmbed request of a YouTube link: fixed scheme, host and path, and
/// the normalized link as one encoded parameter, whatever it holds (`&`,
/// `=`, `#`). `None` for another link.
pub(crate) fn oembed_request(link: &Link) -> Option<Url> {
    if !is_youtube(link) {
        return None;
    }
    oembed_of(link.address().as_str())
}

/// The oEmbed request of a video known by its identifier: every byte of it is
/// written here but the 11 characters that [`VideoId`] checked.
pub(crate) fn video_request(video: &VideoId) -> Option<Url> {
    oembed_of(&format!("https://{OEMBED_HOST}/watch?v={}", video.as_str()))
}

fn oembed_of(address: &str) -> Option<Url> {
    let encoded: String = byte_serialize(address.as_bytes()).collect();
    Url::parse(&format!("{OEMBED}{encoded}")).ok()
}

/// The title in the body of an oEmbed answer, cleaned and bounded (F416);
/// `None` if the body is unreadable or has none.
pub(crate) fn title(body: &[u8]) -> Option<PreviewTitle> {
    let answer: Value = serde_json::from_slice(body).ok()?;
    answer.get("title").and_then(Value::as_str).and_then(clean)
}

/// Reads the oEmbed answer: title (required), channel name and thumbnail.
/// Only a `200` answer of at most `MAX_OEMBED_BYTES` is read; a failure
/// gives no preview, and the page is not read instead (F385).
pub(crate) fn read(response: &Response<'_>) -> Option<Reading> {
    if response.status != STATUS_OK || response.body.len() > MAX_OEMBED_BYTES {
        return None;
    }
    let answer: Value = serde_json::from_slice(response.body).ok()?;
    let field = |name: &str| answer.get(name).and_then(Value::as_str);
    let title = field("title").and_then(clean)?;
    let author = field("author_name").and_then(clean);
    let thumbnail = field("thumbnail_url").and_then(thumbnail);
    let card = Card::Video { title, author };
    Some(Reading { card, thumbnail })
}

/// The thumbnail address, kept only in `https`, on the default port,
/// without credentials, from `ytimg.com` or a host ending in `.ytimg.com`.
fn thumbnail(raw: &str) -> Option<Url> {
    let address = Url::parse(raw).ok()?;
    let Some(Host::Domain(host)) = address.host() else {
        return None;
    };
    let ytimg = host == THUMBNAIL_DOMAIN
        || host
            .strip_suffix(THUMBNAIL_DOMAIN)
            .and_then(|parent| parent.strip_suffix('.'))
            .is_some_and(|label| !label.is_empty() && !label.ends_with('.'));
    let plain =
        address.username().is_empty() && address.password().is_none() && address.port().is_none();
    (address.scheme() == "https" && ytimg && plain).then_some(address)
}

#[cfg(test)]
#[path = "youtube_tests.rs"]
mod tests;
