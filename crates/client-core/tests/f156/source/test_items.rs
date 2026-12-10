//! Erasing test code in code already free of comments and
//! string content: the item carried by `#[cfg(test)]`, its other
//! attributes included, and everything after `#![cfg(test)]`. Line
//! ends stay, the rest becomes blanks.

const ITEM_MARK: &str = "#[cfg(test)]";
const FILE_MARK: &str = "#![cfg(test)]";

/// Words that open an item (function, module, type…), after its
/// visibility: it ends at its `;` or at the end of its `{…}` block. Any
/// other marked item (field, variant, statement) ends at its comma,
/// at its `;` or at the delimiter that surrounds it.
const ITEMS: [&str; 13] = [
    "fn", "mod", "impl", "struct", "enum", "const", "static", "use", "type", "trait", "async",
    "unsafe", "extern",
];

/// `code` without its test code.
pub fn erase(code: &str) -> String {
    let mut chars: Vec<char> = code.chars().collect();
    if let Some(at) = find(&chars, FILE_MARK, 0) {
        let end = chars.len();
        blank(&mut chars, at, end);
    }
    let mut from = 0;
    while let Some(at) = find(&chars, ITEM_MARK, from) {
        let end = marked_end(&chars, at + ITEM_MARK.chars().count());
        blank(&mut chars, at, end);
        from = end;
    }
    chars.into_iter().collect()
}

fn find(chars: &[char], mark: &str, from: usize) -> Option<usize> {
    let mark: Vec<char> = mark.chars().collect();
    (from..chars.len()).find(|&at| chars[at..].starts_with(&mark))
}

fn blank(chars: &mut [char], from: usize, to: usize) {
    let to = to.min(chars.len());
    for c in &mut chars[from..to] {
        if *c != '\n' {
            *c = ' ';
        }
    }
}

/// End of what the attribute ending at `at` carries.
fn marked_end(chars: &[char], mut at: usize) -> usize {
    at = skip_blank(chars, at);
    while chars.get(at) == Some(&'#') && chars.get(skip_blank(chars, at + 1)) == Some(&'[') {
        at = skip_blank(chars, group_end(chars, skip_blank(chars, at + 1)));
    }
    let (first, next) = word(chars, at);
    let mut kind = first;
    if kind == "pub" {
        let mut after = skip_blank(chars, next);
        if chars.get(after) == Some(&'(') {
            after = skip_blank(chars, group_end(chars, after));
        }
        kind = word(chars, after).0;
    }
    if ITEMS.contains(&kind.as_str()) {
        item_end(chars, at)
    } else {
        element_end(chars, at)
    }
}

/// Item: up to the final `;` or the end of its `{…}` block.
fn item_end(chars: &[char], mut at: usize) -> usize {
    while let Some(&c) = chars.get(at) {
        match c {
            ';' => return at + 1,
            '{' => return group_end(chars, at),
            '(' | '[' => at = group_end(chars, at),
            _ => at += 1,
        }
    }
    at
}

/// Field, variant or statement: up to the `,` or `;` of its
/// level (included), or the closing delimiter that surrounds it (not included).
fn element_end(chars: &[char], mut at: usize) -> usize {
    while let Some(&c) = chars.get(at) {
        match c {
            ',' | ';' => return at + 1,
            ')' | ']' | '}' => return at,
            '(' | '[' | '{' => at = group_end(chars, at),
            _ => at += 1,
        }
    }
    at
}

/// Index following the closing delimiter of the group opened at `open`.
fn group_end(chars: &[char], open: usize) -> usize {
    let mut depth = 0usize;
    for (at, c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    chars.len()
}

fn skip_blank(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    at
}

/// Identifier starting at `at`, and the index that follows it.
fn word(chars: &[char], at: usize) -> (String, usize) {
    let mut end = at;
    while chars
        .get(end)
        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    {
        end += 1;
    }
    (chars[at.min(end)..end].iter().collect(), end)
}
