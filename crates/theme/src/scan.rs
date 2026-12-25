//! Look at the text before the TOML parser: `toml_edit` accepts tables nested
//! 80 deep whose keys have 80 parts each, that is thousands of levels in
//! 16 KiB, and freeing them recurses until the stack overflows.
//!
//! Tokens are cut exactly as `toml_parser` does. What this refuses is either
//! malformed TOML or TOML that no theme needs.

/// Tables and lists one in the other: `blobs = [{ stops = [{ … }] }]` takes 4.
const MAX_OPEN: usize = 8;
/// Dots of a key: `backdrop.image.file` has 2.
const MAX_DOTS: usize = 8;

/// Refuses `text`, with the offset of what is wrong, if it has a control
/// character, a multi-line text, a bracket without its match, or nests too
/// deep.
pub(crate) fn check(text: &str) -> Result<(), usize> {
    let bytes = text.as_bytes();
    if let Some(at) = control_character(text) {
        return Err(at);
    }
    let mut open = Vec::with_capacity(MAX_OPEN + 1);
    let mut dots = 0;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let next = after_token(bytes, at, byte)?;
        match byte {
            b'.' => dots += 1,
            b'=' | b',' | b'\n' | b'[' | b']' | b'{' | b'}' => dots = 0,
            _ => {}
        }
        let balanced = match byte {
            b'[' | b'{' => {
                open.push((byte, at));
                open.len() <= MAX_OPEN
            }
            b']' => closes(&mut open, b'['),
            b'}' => closes(&mut open, b'{'),
            _ => true,
        };
        if dots > MAX_DOTS || !balanced {
            return Err(at);
        }
        at = next;
    }
    // Where the forgotten one is, not the end of the file.
    open.last().map_or(Ok(()), |(_, at)| Err(*at))
}

/// Closes the last open bracket, if it is this one.
fn closes(open: &mut Vec<(u8, usize)>, bracket: u8) -> bool {
    open.pop().is_some_and(|(last, _)| last == bracket)
}

/// Offset of the first control character that is neither a tabulation nor
/// part of a line break. Those of Latin-1 (U+0080 to U+009F) count too: the
/// protocol refuses them, and a theme that imports must be able to travel.
fn control_character(text: &str) -> Option<usize> {
    let refused = |&(at, c): &(usize, char)| match c {
        '\t' | '\n' => false,
        '\r' => text.as_bytes().get(at + 1) != Some(&b'\n'),
        _ => c.is_control(),
    };
    text.char_indices().find(refused).map(|(at, _)| at)
}

/// End of the token that starts at `at` with `byte`: always further.
fn after_token(bytes: &[u8], at: usize, byte: u8) -> Result<usize, usize> {
    let until = |stops: &[u8]| {
        let rest = bytes[at + 1..].iter();
        let length = rest.take_while(|byte| !stops.contains(byte)).count();
        at + 1 + length
    };
    match byte {
        b'.' | b'=' | b',' | b'[' | b']' | b'{' | b'}' | b' ' | b'\t' | b'\r' | b'\n' => Ok(at + 1),
        b'#' => Ok(until(b"\n")),
        b'"' | b'\'' => after_text(bytes, at, byte).ok_or(at),
        // A quote inside a bare word opens nothing.
        _ => Ok(until(b".=,[]{} \t#\r\n")),
    }
}

/// End of the text whose quote is at `start`; nothing if it is not closed on
/// its line, or if it is a multi-line text.
fn after_text(bytes: &[u8], start: usize, quote: u8) -> Option<usize> {
    if bytes[start..].starts_with(&[quote; 3]) {
        return None;
    }
    let mut at = start + 1;
    loop {
        match *bytes.get(at)? {
            b'\n' => return None,
            byte if byte == quote => return Some(at + 1),
            b'\\' if quote == b'"' => {
                let escaped = matches!(bytes.get(at + 1), Some(b'\\' | b'"'));
                at += if escaped { 2 } else { 1 };
            }
            _ => at += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_toml_passes() {
        for text in [
            "",
            "# don't [ { \" ' a.b.c.d.e.f.g.h.i.j.k\n",
            "a = \"[[[[[[[[[[ # \\\" {\"\r\n[b.c]\nd = 'x\\'\n",
            "a = [{ b = [{ c = \"\" }] }]\n[[d.e]]\n",
        ] {
            assert_eq!(check(text), Ok(()), "{text:?}");
        }
    }

    #[test]
    fn what_no_theme_needs_is_refused_where_it_is() {
        for (text, at) in [
            ("a = \"\"\"x\"\"\"", 4),
            ("a = '''x'''", 4),
            ("a = \"x\n\"", 4),
            ("a = [}", 5),
            ("a = ]", 4),
            ("a = [", 4),
            ("a = { b = 1\nc = { d = 1 }\n", 4),
            ("a\0", 1),
            ("a\rb", 1),
            ("a\u{7F}", 1),
            ("# é\u{85}", 4),
            ("# é\u{9F}", 4),
            // The quote inside a bare word hides nothing.
            ("a\"[}\"", 3),
        ] {
            assert_eq!(check(text), Err(at), "{text:?}");
        }
    }

    #[test]
    fn nesting_is_bounded() {
        let lists = |n: usize| format!("a = {}{}", "[".repeat(n), "]".repeat(n));
        assert_eq!(check(&lists(8)), Ok(()));
        assert_eq!(check(&lists(9)), Err(12));
        let dotted = |n: usize| format!("{}a = 1", "a.".repeat(n));
        assert_eq!(check(&dotted(8)), Ok(()));
        assert!(check(&dotted(9)).is_err());
        assert!(check(&format!("[{}a]", "a . ".repeat(9))).is_err());
        assert!(check(&format!("{}a = 1", "\"a\".".repeat(9))).is_err());
    }
}
