//! Code of a Rust source, without comments or the content of strings or
//! characters: just enough to look for calls in it. Line ends
//! stay in place, to keep line numbers; the item carried
//! by `#[cfg(test)]` (and the whole file after `#![cfg(test)]`) is
//! erased, the code that follows it is read.
//!
//! The F187 lexer is not reused: its tokens keep neither
//! numbers nor the position of identifiers, which this rule needs.

mod test_items;

/// Code of `source`, comments and test code erased, content of
/// strings and characters replaced by blanks (quotes kept).
pub fn code(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let chars: Vec<char> = source.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        at = match (chars[at], chars.get(at + 1).copied()) {
            ('/', Some('/')) => skip_line_comment(&chars, at),
            ('/', Some('*')) => skip_block_comment(&chars, at, &mut out),
            ('"', _) => string(&chars, at + 1, 0, &mut out),
            ('r', Some('"' | '#')) if is_raw(&chars, at) => raw_string(&chars, at, &mut out),
            ('\'', _) => quote(&chars, at, &mut out),
            (c, _) => {
                out.push(c);
                at + 1
            }
        };
    }
    test_items::erase(&out)
}

fn skip_line_comment(chars: &[char], mut at: usize) -> usize {
    while at < chars.len() && chars[at] != '\n' {
        at += 1;
    }
    at
}

/// Block comment, nested; its line ends are kept.
fn skip_block_comment(chars: &[char], mut at: usize, out: &mut String) -> usize {
    let mut depth = 0;
    while at < chars.len() {
        match (chars[at], chars.get(at + 1).copied()) {
            ('/', Some('*')) => {
                depth += 1;
                at += 2;
            }
            ('*', Some('/')) => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return at;
                }
            }
            (c, _) => {
                if c == '\n' {
                    out.push('\n');
                }
                at += 1;
            }
        }
    }
    at
}

/// `r"…"` or `r#"…"#`, and not an identifier ending in `r`.
fn is_raw(chars: &[char], at: usize) -> bool {
    let before = at.checked_sub(1).map(|i| chars[i]);
    let starts = !before.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut next = at + 1;
    while chars.get(next) == Some(&'#') {
        next += 1;
    }
    starts && chars.get(next) == Some(&'"')
}

fn raw_string(chars: &[char], at: usize, out: &mut String) -> usize {
    let mut hashes = 0;
    let mut next = at + 1;
    while chars.get(next) == Some(&'#') {
        hashes += 1;
        next += 1;
    }
    string(chars, next + 1, hashes, out)
}

/// Content of a string that starts at `at` (after its quote); a
/// raw string (`hashes` > 0 or `r"…"`) knows no escaping,
/// but its `\` change nothing here except in the `\"` case, rare in raw.
fn string(chars: &[char], mut at: usize, hashes: usize, out: &mut String) -> usize {
    out.push('"');
    while at < chars.len() {
        match chars[at] {
            '\\' if hashes == 0 => {
                // A string cut at the end of a line keeps its line.
                if chars.get(at + 1) == Some(&'\n') {
                    out.push('\n');
                }
                at += 2;
            }
            '"' if (0..hashes).all(|k| chars.get(at + 1 + k) == Some(&'#')) => {
                out.push('"');
                return at + 1 + hashes;
            }
            '\n' => {
                out.push('\n');
                at += 1;
            }
            _ => {
                out.push(' ');
                at += 1;
            }
        }
    }
    at
}

/// Character (`'a'`, `'\''`, `'\u{e9}'`) or lifetime (`'a`).
fn quote(chars: &[char], at: usize, out: &mut String) -> usize {
    let close = match chars.get(at + 1) {
        Some('\\') => (at + 3..chars.len()).find(|&i| chars[i] == '\''),
        Some(_) if chars.get(at + 2) == Some(&'\'') => Some(at + 2),
        _ => None,
    };
    match close {
        Some(close) => {
            out.push_str("' '");
            close + 1
        }
        None => {
            out.push('\'');
            at + 1
        }
    }
}
