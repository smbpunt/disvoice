//! Repérage des adresses cliquables (F201).

use std::ops::Range;

/// Débuts d'adresse reconnus, comparés sans tenir compte de la casse ASCII.
const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Caractères retirés de la fin d'une adresse : ponctuation et signes de mise
/// en forme (F201). La parenthèse fermante est traitée à part.
const TRAILING: [char; 10] = ['.', ',', ';', ':', '!', '?', '*', '~', '|', '`'];

/// Plages (en octets) des adresses `http://` et `https://` d'un texte, dans
/// l'ordre. Une adresse commence après un caractère qui n'est ni une lettre ni
/// un chiffre, va jusqu'au premier blanc, et perd en fin la ponctuation et les
/// signes de mise en forme. Il lui faut au moins un caractère après `://`.
pub(crate) fn find_links(text: &str) -> Vec<Range<usize>> {
    let mut links = Vec::new();
    let mut from = 0;
    while let Some(start) = next_scheme(text, from) {
        let scheme_len = scheme_len_at(text, start);
        let rest = text.get(start..).unwrap_or("");
        let raw = rest.split(char::is_whitespace).next().unwrap_or("");
        let end = start + trimmed_len(raw);
        if end > start + scheme_len {
            links.push(start..end);
            from = end;
        } else {
            from = start + 1;
        }
    }
    links
}

/// Position du prochain début d'adresse à partir de `from`, précédé d'un
/// caractère qui n'est ni une lettre ni un chiffre.
fn next_scheme(text: &str, from: usize) -> Option<usize> {
    let mut search = from;
    loop {
        let offset = text.get(search..)?.find(['h', 'H'])?;
        let at = search + offset;
        let after_word = text
            .get(..at)
            .unwrap_or("")
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        if scheme_len_at(text, at) > 0 && !after_word {
            return Some(at);
        }
        search = at + 1;
    }
}

/// Longueur du début d'adresse placé en `at`, ou 0 s'il n'y en a pas.
fn scheme_len_at(text: &str, at: usize) -> usize {
    SCHEMES
        .iter()
        .find(|scheme| {
            text.get(at..at + scheme.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
        })
        .map_or(0, |scheme| scheme.len())
}

/// Longueur d'une adresse brute une fois sa fin nettoyée : ponctuation et
/// signes retirés, ainsi qu'une parenthèse fermante sans son ouvrante.
fn trimmed_len(raw: &str) -> usize {
    let mut url = raw;
    while let Some(last) = url.chars().next_back() {
        let unbalanced_paren = last == ')' && url.matches(')').count() > url.matches('(').count();
        if TRAILING.contains(&last) || unbalanced_paren {
            // `last` est le dernier caractère : la coupe tombe sur une
            // frontière de caractère.
            url = &url[..url.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    url.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        find_links(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn address_runs_to_the_first_blank() {
        assert_eq!(
            found("voir https://exemple.fr/a?b=1 et http://x.org"),
            ["https://exemple.fr/a?b=1", "http://x.org"]
        );
    }

    #[test]
    fn scheme_inside_a_word_is_not_a_link() {
        assert!(found("xhttps://exemple.fr").is_empty());
        assert_eq!(found("(https://exemple.fr)"), ["https://exemple.fr"]);
    }

    #[test]
    fn scheme_alone_is_not_a_link() {
        assert!(found("https:// rien").is_empty());
        assert!(found("https://.").is_empty());
        assert!(found("http").is_empty());
    }

    #[test]
    fn balanced_parenthesis_is_kept() {
        assert_eq!(
            found("https://fr.wikipedia.org/wiki/Rust_(langage))."),
            ["https://fr.wikipedia.org/wiki/Rust_(langage)"]
        );
    }

    #[test]
    fn scheme_ignores_ascii_case() {
        assert_eq!(found("Https://Exemple.fr"), ["Https://Exemple.fr"]);
    }
}
