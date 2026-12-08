//! Code d'un source Rust, sans commentaires ni contenu de chaînes ou de
//! caractères : juste assez pour y chercher des appels. Les fins de ligne
//! restent à leur place, pour garder les numéros de ligne ; l'élément que
//! porte `#[cfg(test)]` (et tout le fichier après `#![cfg(test)]`) est
//! effacé, le code qui le suit est lu.
//!
//! Le lexeur de F187 n'est pas repris : ses jetons ne gardent ni les
//! nombres ni la position des identifiants, dont cette règle a besoin.

mod test_items;

/// Code de `source`, commentaires et code de test effacés, contenu des
/// chaînes et des caractères remplacé par des blancs (guillemets gardés).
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

/// Commentaire de bloc, imbriqué ; ses fins de ligne sont gardées.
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

/// `r"…"` ou `r#"…"#`, et non un identifiant qui finit par `r`.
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

/// Contenu d'une chaîne qui commence à `at` (après son guillemet) ; une
/// chaîne brute (`hashes` > 0 ou `r"…"`) ne connaît pas l'échappement,
/// mais ses `\` n'y changent rien ici que dans le cas `\"`, rare en brut.
fn string(chars: &[char], mut at: usize, hashes: usize, out: &mut String) -> usize {
    out.push('"');
    while at < chars.len() {
        match chars[at] {
            '\\' if hashes == 0 => at += 2,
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

/// Caractère (`'a'`, `'\''`, `'\u{e9}'`) ou durée de vie (`'a`).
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
