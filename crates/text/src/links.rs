//! Detection of clickable addresses (F201).

use std::ops::Range;

/// Recognised address starts, compared ignoring ASCII case.
const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Characters removed from the end of an address: punctuation and
/// formatting markers (F201). The closing parenthesis is handled separately.
const TRAILING: [char; 10] = ['.', ',', ';', ':', '!', '?', '*', '~', '|', '`'];

/// Ranges (in bytes) of the `http://` and `https://` addresses of a text, in
/// order. An address starts after a character that is neither a letter nor
/// a digit, runs to the first blank, and loses trailing punctuation and
/// formatting markers. It needs at least one character after `://`.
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

/// Position of the next address start from `from`, preceded by a
/// character that is neither a letter nor a digit.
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

/// Length of the address start at `at`, or 0 if there is none.
fn scheme_len_at(text: &str, at: usize) -> usize {
    SCHEMES
        .iter()
        .find(|scheme| {
            text.get(at..at + scheme.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
        })
        .map_or(0, |scheme| scheme.len())
}

/// Length of a raw address once its end is cleaned: punctuation and
/// markers removed, as well as a closing parenthesis without its opening one.
fn trimmed_len(raw: &str) -> usize {
    let mut url = raw;
    while let Some(last) = url.chars().next_back() {
        let unbalanced_paren = last == ')' && url.matches(')').count() > url.matches('(').count();
        if TRAILING.contains(&last) || unbalanced_paren {
            // `last` is the last character: the cut falls on a
            // character boundary.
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
