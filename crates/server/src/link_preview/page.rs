//! Reading of a web page (F384, F416, F417, F419): the bytes of a loaded
//! response in, a card without picture and the address of its thumbnail
//! out, or nothing. The page is never executed nor rendered; only the
//! tags of F384 of its head are read (`page/scan.rs`), in its charset
//! (`page/charset.rs`), with their character references decoded
//! (`page/entities.rs`), then cleaned (`text.rs`).

mod charset;
mod entities;
mod scan;
#[cfg(test)]
mod scan_tests;
#[cfg(test)]
mod tests;

use disvoice_protocol::{BoundedText, TextRule};
use encoding_rs::Encoding;
use url::Url;

use super::reading::{Card, Reading, Response, STATUS_OK};
use super::text::clean;

/// Largest page read (F390). The loading stops there already (`outbound/`);
/// a longer body is refused here too.
pub(crate) const MAX_PAGE_BYTES: usize = 1024 * 1024;

/// Longest value read (title, description, address of the thumbnail), in
/// bytes of the page: a longer text is cut (its cleaned length is far
/// shorter), a longer thumbnail address is ignored.
const MAX_VALUE_BYTES: usize = 4096;

/// Reads a page loaded from `page`, the final address after redirections
/// (to resolve a relative thumbnail address, F384). Only a `200` answer is
/// read; without a title after cleaning, there is no preview.
pub(crate) fn read(page: &Url, response: &Response<'_>) -> Option<Reading> {
    if response.status != STATUS_OK || response.body.len() > MAX_PAGE_BYTES {
        return None;
    }
    let document = charset::document(response.body, response.content_type);
    let head = scan::scan(&document.bytes);
    let encoding = charset::of_values(&document, head.charset);
    let title = [head.og_title, head.title]
        .into_iter()
        .find_map(|raw| text(encoding, raw))?;
    let description = [head.og_description, head.description]
        .into_iter()
        .find_map(|raw| text(encoding, raw));
    let site_name = text(encoding, head.og_site_name);
    let thumbnail = head
        .og_image
        .filter(|raw| raw.len() <= MAX_VALUE_BYTES)
        .and_then(|raw| resolve_thumbnail(page, &value(encoding, raw)));
    let card = Card::Page {
        site_name,
        title,
        description,
    };
    Some(Reading { card, thumbnail })
}

/// A text of the page, decoded and cleaned; `None` when absent or empty.
fn text<R: TextRule>(encoding: &'static Encoding, raw: Option<&[u8]>) -> Option<BoundedText<R>> {
    clean(&value(encoding, raw?))
}

/// A value of the page, cut at `MAX_VALUE_BYTES`, decoded from its charset
/// and with its character references decoded.
fn value(encoding: &'static Encoding, raw: &[u8]) -> String {
    let cut = raw.len() > MAX_VALUE_BYTES;
    let raw = raw.get(..MAX_VALUE_BYTES).unwrap_or(raw);
    let (text, _) = encoding.decode_without_bom_handling(raw);
    let text = if cut {
        text.trim_end_matches('\u{FFFD}')
    } else {
        &text
    };
    entities::decode(text)
}

/// Resolves the address of `og:image` from the final address of the page
/// (F384): `http` or `https` only, never the page itself for an empty
/// value. The result is untrusted: it is loaded through the whole check of
/// `outbound/`, like any address.
pub(crate) fn resolve_thumbnail(page: &Url, raw: &str) -> Option<Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let address = page.join(raw).ok()?;
    matches!(address.scheme(), "http" | "https").then_some(address)
}
