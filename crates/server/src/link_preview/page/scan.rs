//! Home-made scanner of the head of a page (F419): it looks for `<title>`
//! and a few `<meta>` only, in one linear pass over the bytes of an
//! ASCII-compatible document. Every step moves forward; it stops at
//! `</head>`, at `<body>`, after `MAX_TAGS` tags, or at the first construct
//! that never closes. Nothing is executed, rendered nor followed: scripts,
//! styles, frames, links (canonical, oEmbed, icons) and `http-equiv`
//! other than the charset are skipped.

use super::charset::charset_parameter;

/// Most tags read in a page (opening and closing).
pub(super) const MAX_TAGS: usize = 8192;

/// Elements whose content is raw text: skipped up to their closing tag.
const RAW_TEXT: [&[u8]; 9] = [
    b"script",
    b"style",
    b"noscript",
    b"template",
    b"textarea",
    b"xmp",
    b"iframe",
    b"noembed",
    b"noframes",
];

/// Raw values found in the head, as slices of the document, not decoded.
/// The first occurrence of each wins.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Head<'a> {
    pub(super) title: Option<&'a [u8]>,
    pub(super) og_title: Option<&'a [u8]>,
    pub(super) og_description: Option<&'a [u8]>,
    pub(super) description: Option<&'a [u8]>,
    pub(super) og_site_name: Option<&'a [u8]>,
    pub(super) og_image: Option<&'a [u8]>,
    /// Label of `<meta charset>` or of `<meta http-equiv="content-type">`.
    pub(super) charset: Option<&'a [u8]>,
}

/// Attributes of a `<meta>` that matter.
#[derive(Default)]
struct Meta<'a> {
    property: Option<&'a [u8]>,
    name: Option<&'a [u8]>,
    content: Option<&'a [u8]>,
    charset: Option<&'a [u8]>,
    content_type: bool,
}

/// Scans the head of the document.
pub(super) fn scan(doc: &[u8]) -> Head<'_> {
    let mut head = Head::default();
    let mut at = 0;
    let mut tags = 0;
    while let Some(next) = step(doc, at, &mut head, &mut tags) {
        at = next;
    }
    head
}

/// Reads the construct starting at the next `<` from `at`; gives where to
/// go on, always after `at`, or `None` to stop.
fn step<'a>(doc: &'a [u8], at: usize, head: &mut Head<'a>, tags: &mut usize) -> Option<usize> {
    let open = at + find(doc.get(at..)?, b'<')?;
    let rest = doc.get(open + 1..)?;
    match *rest.first()? {
        b'!' if rest.starts_with(b"!--") => after_comment(doc, open + 4),
        b'!' | b'?' => after_gt(doc, open),
        b'/' => {
            *tags += 1;
            let name = name_at(doc, open + 2);
            if *tags > MAX_TAGS || name.eq_ignore_ascii_case(b"head") {
                return None;
            }
            after_gt(doc, open)
        }
        first if first.is_ascii_alphabetic() => start_tag(doc, open, head, tags),
        _ => Some(open + 1),
    }
}

/// Position after a comment whose body starts at `body`: `<!-->` and
/// `<!--->` are empty comments, as in browsers; else up to `-->`.
fn after_comment(doc: &[u8], body: usize) -> Option<usize> {
    let rest = doc.get(body..)?;
    if rest.starts_with(b">") {
        return Some(body + 1);
    }
    if rest.starts_with(b"->") {
        return Some(body + 2);
    }
    Some(body + find_seq(rest, b"-->")? + 3)
}

/// An opening tag at `open`.
fn start_tag<'a>(
    doc: &'a [u8],
    open: usize,
    head: &mut Head<'a>,
    tags: &mut usize,
) -> Option<usize> {
    *tags += 1;
    let name = name_at(doc, open + 1);
    if *tags > MAX_TAGS || name.eq_ignore_ascii_case(b"body") {
        return None;
    }
    let mut meta = Meta::default();
    let is_meta = name.eq_ignore_ascii_case(b"meta");
    let gt = attributes(doc, open + 1 + name.len(), |key, value| {
        if is_meta {
            meta.read(key, value);
        }
    })?;
    let after = gt + 1;
    if is_meta {
        meta.store(head);
        return Some(after);
    }
    if name.eq_ignore_ascii_case(b"title") {
        let close = find_close(doc.get(after..)?, b"title")?;
        head.title.get_or_insert(doc.get(after..after + close)?);
        return Some(after + close);
    }
    if RAW_TEXT.iter().any(|raw| name.eq_ignore_ascii_case(raw)) {
        return Some(after + find_close(doc.get(after..)?, name)?);
    }
    Some(after)
}

impl<'a> Meta<'a> {
    fn read(&mut self, key: &'a [u8], value: &'a [u8]) {
        let slot = if key.eq_ignore_ascii_case(b"property") {
            &mut self.property
        } else if key.eq_ignore_ascii_case(b"name") {
            &mut self.name
        } else if key.eq_ignore_ascii_case(b"content") {
            &mut self.content
        } else if key.eq_ignore_ascii_case(b"charset") {
            &mut self.charset
        } else {
            self.content_type |= key.eq_ignore_ascii_case(b"http-equiv")
                && value.trim_ascii().eq_ignore_ascii_case(b"content-type");
            return;
        };
        slot.get_or_insert(value);
    }

    fn store(self, head: &mut Head<'a>) {
        if let Some(label) = self.charset {
            head.charset.get_or_insert(label);
        }
        if self.content_type
            && let Some(label) = self.content.and_then(charset_parameter)
        {
            head.charset.get_or_insert(label);
        }
        let Some(content) = self.content else {
            return;
        };
        for key in [self.property, self.name].into_iter().flatten() {
            let key = key.trim_ascii();
            let slot = if key.eq_ignore_ascii_case(b"og:title") {
                &mut head.og_title
            } else if key.eq_ignore_ascii_case(b"og:description") {
                &mut head.og_description
            } else if key.eq_ignore_ascii_case(b"description") {
                &mut head.description
            } else if key.eq_ignore_ascii_case(b"og:site_name") {
                &mut head.og_site_name
            } else if key.eq_ignore_ascii_case(b"og:image") {
                &mut head.og_image
            } else {
                continue;
            };
            slot.get_or_insert(content);
        }
    }
}

/// Walks the attributes from `at` to the closing `>` of the tag, calling
/// `found` for each; gives the position of `>`, or `None` when the tag
/// never closes (also inside a quoted value).
fn attributes<'a>(
    doc: &'a [u8],
    mut at: usize,
    mut found: impl FnMut(&'a [u8], &'a [u8]),
) -> Option<usize> {
    loop {
        at = skip(doc, at, |b| b.is_ascii_whitespace() || b == b'/');
        match *doc.get(at)? {
            b'>' => return Some(at),
            b'=' => {
                at += 1;
                continue;
            }
            _ => {}
        }
        let key_end = skip(doc, at, |b| {
            !(b.is_ascii_whitespace() || matches!(b, b'=' | b'>' | b'/'))
        });
        let key = doc.get(at..key_end)?;
        at = skip(doc, key_end, |b| b.is_ascii_whitespace());
        if doc.get(at) != Some(&b'=') {
            found(key, b"");
            continue;
        }
        at = skip(doc, at + 1, |b| b.is_ascii_whitespace());
        let quote = *doc.get(at)?;
        if quote == b'"' || quote == b'\'' {
            let end = at + 1 + find(doc.get(at + 1..)?, quote)?;
            found(key, doc.get(at + 1..end)?);
            at = end + 1;
        } else {
            let end = skip(doc, at, |b| !(b.is_ascii_whitespace() || b == b'>'));
            found(key, doc.get(at..end)?);
            at = end;
        }
    }
}

/// First position from `at` whose byte does not satisfy `keep`.
fn skip(doc: &[u8], at: usize, keep: impl Fn(u8) -> bool) -> usize {
    let rest = doc.get(at..).unwrap_or_default();
    at + rest.iter().position(|&b| !keep(b)).unwrap_or(rest.len())
}

/// Name of a tag starting at `at`: ASCII letters and digits.
fn name_at(doc: &[u8], at: usize) -> &[u8] {
    let end = skip(doc, at, |b| b.is_ascii_alphanumeric());
    doc.get(at..end).unwrap_or_default()
}

/// Position just after the next `>` from `at`.
fn after_gt(doc: &[u8], at: usize) -> Option<usize> {
    Some(at + find(doc.get(at..)?, b'>')? + 1)
}

fn find(haystack: &[u8], byte: u8) -> Option<usize> {
    haystack.iter().position(|&b| b == byte)
}

fn find_seq(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Position of the closing tag `</name` (any case) followed by a byte that
/// ends a tag name.
fn find_close(haystack: &[u8], name: &[u8]) -> Option<usize> {
    let mut at = 0;
    loop {
        let open = at + find(haystack.get(at..)?, b'<')?;
        let rest = haystack.get(open + 1..)?;
        let closes = rest.first() == Some(&b'/')
            && rest
                .get(1..=name.len())
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
            && !rest
                .get(name.len() + 1)
                .is_some_and(|b| b.is_ascii_alphanumeric());
        if closes {
            return Some(open);
        }
        at = open + 1;
    }
}
