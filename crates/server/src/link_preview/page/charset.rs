//! Charset of a page (F419), by `encoding_rs`, in the order of the browsers:
//! byte order mark, `charset` of the HTTP header, `<meta charset>` or
//! `http-equiv`, then UTF-8 when the bytes are valid UTF-8, else
//! windows-1252.

use std::borrow::Cow;

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252, X_USER_DEFINED};

/// A document ready to be scanned: ASCII-compatible bytes, and the charset
/// that decides how its values are decoded when it is known before the
/// scan.
pub(super) struct Document<'a> {
    pub(super) bytes: Cow<'a, [u8]>,
    pub(super) known: Option<&'static Encoding>,
}

/// Prepares the body: the charset given by a byte order mark or by the
/// header is known before the scan. A charset that is not ASCII-compatible
/// (UTF-16, ISO-2022-JP) cannot be scanned byte by byte: the whole body is
/// then decoded to UTF-8 first (at most the size of a page, F390).
pub(super) fn document<'a>(body: &'a [u8], content_type: Option<&str>) -> Document<'a> {
    let from_bom = Encoding::for_bom(body).map(|(encoding, _)| encoding);
    let from_header = content_type
        .and_then(|value| charset_parameter(value.as_bytes()))
        .and_then(Encoding::for_label);
    match from_bom.or(from_header) {
        Some(encoding) if !encoding.is_ascii_compatible() => {
            let (text, _, _) = encoding.decode(body);
            Document {
                bytes: Cow::Owned(text.into_owned().into_bytes()),
                known: Some(UTF_8),
            }
        }
        known => Document {
            bytes: Cow::Borrowed(body),
            known,
        },
    }
}

/// The charset of the values: known before the scan, else the label of a
/// `<meta>` (UTF-16 there means UTF-8 and `x-user-defined` windows-1252,
/// as in browsers), else UTF-8 if the bytes are valid, else windows-1252.
pub(super) fn of_values(document: &Document<'_>, meta_label: Option<&[u8]>) -> &'static Encoding {
    if let Some(known) = document.known {
        return known;
    }
    let from_meta = meta_label.and_then(Encoding::for_label).map(|encoding| {
        if encoding == UTF_16LE || encoding == UTF_16BE {
            UTF_8
        } else if encoding == X_USER_DEFINED {
            WINDOWS_1252
        } else {
            encoding
        }
    });
    from_meta.unwrap_or_else(|| {
        if std::str::from_utf8(&document.bytes).is_ok() {
            UTF_8
        } else {
            WINDOWS_1252
        }
    })
}

/// Value of the `charset=` parameter of a content type, without quotes.
pub(super) fn charset_parameter(content_type: &[u8]) -> Option<&[u8]> {
    let start = content_type
        .windows(8)
        .position(|window| window.eq_ignore_ascii_case(b"charset="))?;
    let value = content_type.get(start + 8..)?.trim_ascii_start();
    let value = value
        .strip_prefix(b"\"")
        .or_else(|| value.strip_prefix(b"'"))
        .unwrap_or(value);
    let end = value
        .iter()
        .position(|&b| matches!(b, b';' | b'"' | b'\'') || b.is_ascii_whitespace())
        .unwrap_or(value.len());
    value.get(..end)
}

#[cfg(test)]
mod tests {
    use encoding_rs::{ISO_8859_2, KOI8_R, SHIFT_JIS};

    use super::*;

    fn charset(body: &[u8], header: Option<&str>, meta: Option<&[u8]>) -> &'static Encoding {
        of_values(&document(body, header), meta)
    }

    #[test]
    fn the_charset_follows_the_order_of_the_browsers() {
        let latin = b"caf\xe9";
        assert_eq!(
            charset(b"\xEF\xBB\xBFx", Some("text/html; charset=koi8-r"), None),
            UTF_8
        );
        assert_eq!(
            charset(latin, Some("text/html; charset=\"KOI8-R\""), Some(b"utf-8")),
            KOI8_R
        );
        assert_eq!(
            charset(latin, Some("text/html"), Some(b" iso-8859-2 ")),
            ISO_8859_2
        );
        assert_eq!(charset(latin, None, Some(b"unknown-label")), WINDOWS_1252);
        assert_eq!(charset("café".as_bytes(), None, None), UTF_8);
        assert_eq!(charset(latin, None, None), WINDOWS_1252);
        assert_eq!(charset(latin, None, Some(b"utf-16")), UTF_8);
        assert_eq!(charset(latin, None, Some(b"x-user-defined")), WINDOWS_1252);
        assert_eq!(
            charset(latin, Some("text/html;charset=shift_jis"), None),
            SHIFT_JIS
        );
    }

    #[test]
    fn a_utf16_page_is_decoded_before_the_scan() {
        let mut body = vec![0xFF, 0xFE];
        for unit in "<title>été</title>".encode_utf16() {
            body.extend_from_slice(&unit.to_le_bytes());
        }
        let document = document(&body, None);
        assert_eq!(document.bytes.as_ref(), "<title>été</title>".as_bytes());
        assert_eq!(of_values(&document, Some(b"windows-1252")), UTF_8);
    }
}
