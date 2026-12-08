//! Effacement du code de test dans un code déjà sans commentaires ni
//! contenu de chaînes : l'élément que porte `#[cfg(test)]`, ses autres
//! attributs compris, et tout ce qui suit `#![cfg(test)]`. Les fins de
//! ligne restent, le reste devient des blancs.

const ITEM_MARK: &str = "#[cfg(test)]";
const FILE_MARK: &str = "#![cfg(test)]";

/// Mots qui ouvrent un élément (fonction, module, type…), après sa
/// visibilité : il finit à son `;` ou à la fin de son bloc `{…}`. Tout
/// autre élément marqué (champ, variante, instruction) finit à sa virgule,
/// à son `;` ou au délimiteur qui l'entoure.
const ITEMS: [&str; 13] = [
    "fn", "mod", "impl", "struct", "enum", "const", "static", "use", "type", "trait", "async",
    "unsafe", "extern",
];

/// `code` sans son code de test.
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

/// Fin de ce que porte l'attribut qui finit à `at`.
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

/// Élément : jusqu'au `;` final ou jusqu'à la fin de son bloc `{…}`.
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

/// Champ, variante ou instruction : jusqu'à la `,` ou au `;` de son
/// niveau (compris), ou au délimiteur fermant qui l'entoure (non compris).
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

/// Indice qui suit le délimiteur fermant du groupe ouvert à `open`.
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

/// Identifiant qui commence à `at`, et l'indice qui le suit.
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
