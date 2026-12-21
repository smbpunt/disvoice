//! Home-made page reader: `<title>` and `<meta>` of the head only, one
//! linear pass on the bytes (ASCII-compatible charsets), bounded.

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use std::time::Instant;

pub const MAX_TAGS: usize = 8192;
const MAX_VALUE: usize = 4096;

#[derive(Debug, Default, Clone)]
pub struct Page {
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image: Option<String>,
    pub charset: &'static str,
    pub tags: usize,
}

#[derive(Default)]
struct Raw<'a> {
    title: Option<&'a [u8]>,
    og_title: Option<&'a [u8]>,
    tw_title: Option<&'a [u8]>,
    og_desc: Option<&'a [u8]>,
    tw_desc: Option<&'a [u8]>,
    desc: Option<&'a [u8]>,
    site: Option<&'a [u8]>,
    og_image: Option<&'a [u8]>,
    tw_image: Option<&'a [u8]>,
    charset: Option<&'a [u8]>,
}

fn find(h: &[u8], b: u8) -> Option<usize> {
    h.iter().position(|&x| x == b)
}

fn find_seq(h: &[u8], n: &[u8]) -> Option<usize> {
    let mut i = 0;
    while let Some(p) = find(&h[i..], n[0]) {
        let at = i + p;
        if h.len() - at < n.len() {
            return None;
        }
        if &h[at..at + n.len()] == n {
            return Some(at);
        }
        i = at + 1;
    }
    None
}

/// Position of `</name` (any case).
fn find_close(h: &[u8], name: &[u8]) -> Option<usize> {
    let mut i = 0;
    while let Some(p) = find(&h[i..], b'<') {
        let at = i + p;
        let rest = &h[at + 1..];
        if rest.len() > name.len()
            && rest[0] == b'/'
            && rest[1..=name.len()].eq_ignore_ascii_case(name)
        {
            return Some(at);
        }
        i = at + 1;
    }
    None
}

fn cap(v: &[u8]) -> &[u8] {
    &v[..v.len().min(MAX_VALUE)]
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

/// Walks the attributes from `j` to the closing `>`; calls `f` for each.
/// `None` when the tag never closes.
fn attrs<'a>(b: &'a [u8], mut j: usize, mut f: impl FnMut(&'a [u8], &'a [u8])) -> Option<usize> {
    let n = b.len();
    loop {
        while j < n && (is_ws(b[j]) || b[j] == b'/') {
            j += 1;
        }
        if j >= n {
            return None;
        }
        if b[j] == b'>' {
            return Some(j);
        }
        let start = j;
        while j < n && !is_ws(b[j]) && !matches!(b[j], b'=' | b'>' | b'/') {
            j += 1;
        }
        let name = &b[start..j];
        if name.is_empty() {
            j += 1;
            continue;
        }
        while j < n && is_ws(b[j]) {
            j += 1;
        }
        if j < n && b[j] == b'=' {
            j += 1;
            while j < n && is_ws(b[j]) {
                j += 1;
            }
            if j >= n {
                return None;
            }
            if b[j] == b'"' || b[j] == b'\'' {
                let q = b[j];
                let e = find(&b[j + 1..], q)?;
                f(name, cap(&b[j + 1..j + 1 + e]));
                j = j + 2 + e;
            } else {
                let s = j;
                while j < n && !is_ws(b[j]) && b[j] != b'>' {
                    j += 1;
                }
                f(name, cap(&b[s..j]));
            }
        } else {
            f(name, b"");
        }
    }
}

fn scan(b: &[u8], max_tags: usize) -> (Raw<'_>, usize) {
    let mut raw = Raw::default();
    let mut i = 0;
    let n = b.len();
    let mut tags = 0;
    while i < n {
        let Some(p) = find(&b[i..], b'<') else { break };
        i += p;
        let rest = &b[i + 1..];
        let Some(&c) = rest.first() else { break };
        if rest.starts_with(b"!--") {
            match find_seq(&b[i + 4..], b"-->") {
                Some(e) => i = i + 4 + e + 3,
                None => break,
            }
            continue;
        }
        if c == b'!' || c == b'?' {
            match find(&b[i..], b'>') {
                Some(e) => i += e + 1,
                None => break,
            }
            continue;
        }
        if c == b'/' {
            if rest.len() >= 5 && rest[1..5].eq_ignore_ascii_case(b"head") {
                break;
            }
            match find(&b[i..], b'>') {
                Some(e) => i += e + 1,
                None => break,
            }
            continue;
        }
        if !c.is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < n && b[j].is_ascii_alphanumeric() {
            j += 1;
        }
        let name = &b[i + 1..j];
        tags += 1;
        if tags > max_tags || name.eq_ignore_ascii_case(b"body") {
            break;
        }
        let is_meta = name.eq_ignore_ascii_case(b"meta");
        let (mut key, mut content, mut charset, mut equiv_ct) =
            (None::<&[u8]>, None::<&[u8]>, None::<&[u8]>, false);
        let end = attrs(b, j, |k, v| {
            if !is_meta {
                return;
            }
            if k.eq_ignore_ascii_case(b"property") || k.eq_ignore_ascii_case(b"name") {
                key.get_or_insert(v);
            } else if k.eq_ignore_ascii_case(b"content") {
                content.get_or_insert(v);
            } else if k.eq_ignore_ascii_case(b"charset") {
                charset.get_or_insert(v);
            } else if k.eq_ignore_ascii_case(b"http-equiv")
                && v.eq_ignore_ascii_case(b"content-type")
            {
                equiv_ct = true;
            }
        });
        let Some(end) = end else { break };
        i = end + 1;
        if is_meta {
            if let Some(cs) = charset {
                raw.charset.get_or_insert(cs);
            }
            if equiv_ct {
                if let Some(cs) = content.and_then(charset_param) {
                    raw.charset.get_or_insert(cs);
                }
            }
            if let (Some(k), Some(v)) = (key, content) {
                let slot = match k.to_ascii_lowercase().as_slice() {
                    b"og:title" => &mut raw.og_title,
                    b"twitter:title" => &mut raw.tw_title,
                    b"og:description" => &mut raw.og_desc,
                    b"twitter:description" => &mut raw.tw_desc,
                    b"description" => &mut raw.desc,
                    b"og:site_name" => &mut raw.site,
                    b"og:image" | b"og:image:url" | b"og:image:secure_url" => &mut raw.og_image,
                    b"twitter:image" | b"twitter:image:src" => &mut raw.tw_image,
                    _ => continue,
                };
                slot.get_or_insert(v);
            }
            continue;
        }
        for raw_text in [
            &b"title"[..],
            b"script",
            b"style",
            b"noscript",
            b"template",
            b"textarea",
            b"svg",
        ] {
            if name.eq_ignore_ascii_case(raw_text) {
                let Some(e) = find_close(&b[i..], raw_text) else {
                    if raw_text == b"title" {
                        raw.title.get_or_insert(cap(&b[i..]));
                    }
                    return (raw, tags);
                };
                if raw_text == b"title" {
                    raw.title.get_or_insert(cap(&b[i..i + e]));
                }
                i += e;
                break;
            }
        }
    }
    (raw, tags)
}

fn charset_param(v: &[u8]) -> Option<&[u8]> {
    let lower = v.to_ascii_lowercase();
    let p = find_seq(&lower, b"charset=")?;
    let s = &v[p + 8..];
    let s = s.strip_prefix(b"\"").unwrap_or(s);
    let e = s
        .iter()
        .position(|&c| matches!(c, b';' | b'"' | b' '))
        .unwrap_or(s.len());
    Some(&s[..e])
}

pub fn parse(b: &[u8], header_content_type: Option<&str>) -> Page {
    parse_with(b, header_content_type, MAX_TAGS)
}

pub fn parse_with(b: &[u8], header_content_type: Option<&str>, max_tags: usize) -> Page {
    let (raw, tags) = scan(b, max_tags);
    let from_header = header_content_type
        .and_then(|ct| charset_param(ct.as_bytes()))
        .and_then(Encoding::for_label);
    let bom = Encoding::for_bom(b).map(|(e, _)| e);
    let from_meta = raw.charset.and_then(Encoding::for_label);
    let enc = from_header
        .or(bom)
        .or(from_meta)
        .unwrap_or(if std::str::from_utf8(b).is_ok() {
            UTF_8
        } else {
            WINDOWS_1252
        });
    // UTF-16 labels in a meta mean UTF-8 (HTML rule); UTF-16 by BOM is not read here.
    let enc = if enc == encoding_rs::UTF_16LE || enc == encoding_rs::UTF_16BE {
        UTF_8
    } else {
        enc
    };
    let text = |v: Option<&[u8]>, max: usize| -> Option<String> {
        let v = v?;
        let (s, _) = enc.decode_without_bom_handling(v);
        let s = clean(&entities(&s), max);
        (!s.is_empty()).then_some(s)
    };
    let raw_text = |v: Option<&[u8]>| -> Option<String> {
        let (s, _) = enc.decode_without_bom_handling(v?);
        let s = entities(&s).trim().to_owned();
        (!s.is_empty()).then_some(s)
    };
    Page {
        title: text(raw.og_title, 150)
            .or_else(|| text(raw.tw_title, 150))
            .or_else(|| text(raw.title, 150)),
        description: text(raw.og_desc, 300)
            .or_else(|| text(raw.tw_desc, 300))
            .or_else(|| text(raw.desc, 300)),
        site_name: text(raw.site, 64),
        image: raw_text(raw.og_image).or_else(|| raw_text(raw.tw_image)),
        charset: enc.name(),
        tags,
    }
}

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

fn named(n: &str) -> Option<char> {
    if let Some(p) = LATIN1.iter().position(|x| *x == n) {
        return char::from_u32(0xA0 + p as u32);
    }
    Some(match n {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "trade" => '™',
        "euro" => '€',
        "oelig" => 'œ',
        "OElig" => 'Œ',
        _ => return None,
    })
}

/// One pass: `&amp;lt;` gives `&lt;`.
pub fn entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let end = rest[1..]
            .char_indices()
            .take(32)
            .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '#'))
            .map(|(i, c)| (i + 1, c));
        let Some((e, ';')) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let body = &rest[1..e];
        let c = if let Some(h) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
            u32::from_str_radix(h, 16).ok().map(|v| {
                char::from_u32(v)
                    .filter(|&c| c != '\0')
                    .unwrap_or('\u{FFFD}')
            })
        } else if let Some(d) = body.strip_prefix('#') {
            d.parse::<u32>().ok().map(|v| {
                char::from_u32(v)
                    .filter(|&c| c != '\0')
                    .unwrap_or('\u{FFFD}')
            })
        } else {
            named(body)
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn is_format(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
        | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0xE0001 | 0xE0020..=0xE007F)
}

fn is_combining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    let mut marks = 0;
    let mut count = 0;
    for c in s.chars() {
        let c = if c.is_whitespace() || c == '\u{2028}' || c == '\u{2029}' {
            ' '
        } else {
            c
        };
        if c.is_control() || is_format(c) {
            continue;
        }
        if c == ' ' {
            space = !out.is_empty();
            continue;
        }
        if is_combining(c) {
            marks += 1;
            if marks > 4 {
                continue;
            }
        } else {
            marks = 0;
        }
        if space {
            out.push(' ');
            count += 1;
            space = false;
        }
        if count == max {
            out.pop();
            out.push('…');
            return out;
        }
        out.push(c);
        count += 1;
    }
    out
}

fn time_it(input: &[u8], max_tags: usize) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let p = parse_with(std::hint::black_box(input), None, max_tags);
        std::hint::black_box(p);
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    best
}

fn hostile_input(kind: &str, size: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(size + 64);
    match kind {
        "only <" => v.resize(size, b'<'),
        "meta" => {
            v.extend_from_slice(b"<html><head>");
            while v.len() + 10 <= size {
                v.extend_from_slice(b"<meta a=b>");
            }
        }
        "unclosed attribute" => {
            v.extend_from_slice(b"<html><head><meta property=\"og:title\" content=\"");
            v.resize(size, b'a');
        }
        "10,000 levels" => {
            v.extend_from_slice(b"<html><head>");
            let per = size / 10_000;
            for _ in 0..10_000 {
                v.extend_from_slice(b"<div class=\"");
                v.resize(v.len() + per.saturating_sub(14), b'x');
                v.extend_from_slice(b"\">");
            }
        }
        "unclosed comment" => {
            v.extend_from_slice(b"<html><head><!--");
            v.resize(size, b'-');
        }
        "</ without end" => {
            while v.len() + 3 <= size {
                v.extend_from_slice(b"<a<");
            }
        }
        "title of entities" => {
            v.extend_from_slice(b"<html><head><title>");
            while v.len() + 10 <= size {
                v.extend_from_slice(b"&amp;lt;&#");
            }
        }
        _ => unreachable!(),
    }
    v
}

pub fn hostile() {
    println!("== (d) parser on hostile input (best of 5, release build)");
    for kind in [
        "only <",
        "meta",
        "unclosed attribute",
        "10,000 levels",
        "unclosed comment",
        "</ without end",
        "title of entities",
    ] {
        for max_tags in [MAX_TAGS, usize::MAX] {
            let half = hostile_input(kind, 512 * 1024);
            let full = hostile_input(kind, 1024 * 1024);
            let (a, b) = (time_it(&half, max_tags), time_it(&full, max_tags));
            let p = parse_with(&full, None, max_tags);
            let lim = if max_tags == MAX_TAGS {
                "8192 tags"
            } else {
                "no tag limit"
            };
            println!(
                "  {kind} ({lim}): 512 KiB {a:.3} ms, 1 MiB {b:.3} ms, ratio {:.2}, tags seen {}, title {:?}",
                b / a.max(1e-6),
                p.tags,
                p.title.as_ref().map(|t| t.chars().count())
            );
        }
    }
    // Sanity on sample snippets.
    let s = "<html><head><meta charset=iso-8859-1><title>Caf\u{e9}</title><meta property='og:title' content=\"A &amp;lt; &eacute;t&eacute; \u{202e}gpj.exe\"></head>";
    let latin: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
    let p = parse(&latin, None);
    println!("  sample: {:?}", p);
}
