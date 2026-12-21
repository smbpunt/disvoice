//! HTML character references of a page value (F416), decoded in one pass:
//! `&amp;lt;` gives `&lt;`, never `<`. Numeric references, and the named
//! ones of Latin-1, of the HTML syntax and of the typographic punctuation.
//! An unknown or unterminated reference stays as written.

/// Longest reference body read after `&` (`#x10FFFF` or a name).
const MAX_REFERENCE: usize = 32;

/// Named references from U+00A0 to U+00FF, in code point order.
const LATIN1: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf",
    "laquo", "not", "shy", "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro",
    "para", "middot", "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest",
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute",
    "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH", "Ntilde", "Ograve", "Oacute",
    "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute",
    "THORN", "szlig", "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
    "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde",
    "ograve", "oacute", "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc",
    "uuml", "yacute", "thorn", "yuml",
];

/// Other named references: HTML syntax and typography.
const OTHERS: [(&str, char); 36] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("OElig", 'Œ'),
    ("oelig", 'œ'),
    ("Scaron", 'Š'),
    ("scaron", 'š'),
    ("Yuml", 'Ÿ'),
    ("fnof", 'ƒ'),
    ("circ", 'ˆ'),
    ("tilde", '˜'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
    ("zwnj", '\u{200C}'),
    ("zwj", '\u{200D}'),
    ("lrm", '\u{200E}'),
    ("rlm", '\u{200F}'),
    ("ndash", '–'),
    ("mdash", '—'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("sbquo", '‚'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("bdquo", '„'),
    ("dagger", '†'),
    ("Dagger", '‡'),
    ("bull", '•'),
    ("hellip", '…'),
    ("permil", '‰'),
    ("lsaquo", '‹'),
    ("rsaquo", '›'),
    ("euro", '€'),
];

/// Decodes the references of the text, in one pass.
pub(super) fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp + 1..];
        match reference(rest) {
            Some((c, used)) => {
                out.push(c);
                rest = &rest[used..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

/// The reference at the start of `rest` (just after `&`): its character
/// and the bytes it takes, `;` included.
fn reference(rest: &str) -> Option<(char, usize)> {
    let body_len = rest
        .bytes()
        .take(MAX_REFERENCE + 1)
        .position(|b| !(b.is_ascii_alphanumeric() || b == b'#'))?;
    if rest.as_bytes().get(body_len) != Some(&b';') {
        return None;
    }
    let body = &rest[..body_len];
    let c = match body.strip_prefix('#') {
        Some(number) => numeric(number)?,
        None => named(body)?,
    };
    Some((c, body_len + 1))
}

/// `#123` or `#x7B`: an invalid code point gives U+FFFD, and the C1 range
/// reads as windows-1252, as in browsers.
fn numeric(number: &str) -> Option<char> {
    let (digits, radix) = match number.strip_prefix(['x', 'X']) {
        Some(hex) => (hex, 16),
        None => (number, 10),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: u32 = 0;
    for digit in digits.chars() {
        let digit = digit.to_digit(radix)?;
        value = value.saturating_mul(radix).saturating_add(digit);
    }
    if (0x80..=0x9F).contains(&value) {
        let byte = [u8::try_from(value).ok()?];
        let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(&byte);
        return text.chars().next();
    }
    Some(match char::from_u32(value) {
        Some('\0') | None => '\u{FFFD}',
        Some(c) => c,
    })
}

fn named(name: &str) -> Option<char> {
    if let Some(index) = LATIN1.iter().position(|known| *known == name) {
        return char::from_u32(0xA0 + u32::try_from(index).ok()?);
    }
    OTHERS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, c)| *c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_decoded_once() {
        let table = [
            ("&amp;lt;b&amp;gt;", "&lt;b&gt;"),
            (
                "Caf&eacute; &laquo;&nbsp;x&nbsp;&raquo; &copy;",
                "Café «\u{A0}x\u{A0}» ©",
            ),
            (
                "&ldquo;Q&rdquo; &mdash; &hellip; &rsquo;&euro;",
                "“Q” — … ’€",
            ),
            ("&#233;&#xE9;&#XE9;&#x1F600;", "éé\u{E9}😀"),
            ("&#146;&#150;", "’–"),
            (
                "&#0;&#xD800;&#x110000;&#99999999999999;",
                "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
            ),
            ("&#x202E;txt", "\u{202E}txt"),
            (
                "a & b &amp c &unknown; &#; &#x; &#12a;",
                "a & b &amp c &unknown; &#; &#x; &#12a;",
            ),
            ("&", "&"),
            ("&é;", "&é;"),
        ];
        for (raw, expected) in table {
            assert_eq!(decode(raw), expected, "{raw}");
        }
    }

    #[test]
    fn a_long_reference_body_is_left_as_written() {
        let long = format!("&{};", "a".repeat(100));
        assert_eq!(decode(&long), long);
        let digits = format!("&#{};", "9".repeat(40));
        assert_eq!(decode(&digits), digits);
    }
}
