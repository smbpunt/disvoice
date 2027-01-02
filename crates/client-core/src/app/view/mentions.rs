//! Mentions on screen: each span drawn with the current nickname of the
//! member it designates, highlighted if the server retained them (F112,
//! F281), `@all` highlighted (F114), message that mentions me highlighted
//! (F115), nicknames proposed under the composer (F113). Who is mentioned
//! comes from the server (`mentions` of the message) and where, from its
//! spans: no nickname is searched in the text, only `@all`.

use std::ops::Range;

use disvoice_protocol::{EVERYONE_MENTION, MentionSet, UserId};

use super::super::composer::Proposed;
use super::super::intent::Intent;
use super::SuggestionView;

/// Is the member of a span highlighted: retained as mentioned by the
/// server (F112)? With `@all`, the server does not give the list of the
/// mentioned: no span is highlighted, only `@all`.
pub(super) fn is_mentioned(mentions: &MentionSet, user_id: UserId) -> bool {
    match mentions {
        MentionSet::Users { users } => users.as_slice().contains(&user_id),
        MentionSet::Everyone | MentionSet::Unknown => false,
    }
}

/// Ranges of `text` (in bytes) holding `@all`: at the start of the text or
/// after a blank (`previous`: character that precedes `text` on its line),
/// ignoring case, followed by the end of the text or a character that is
/// neither letter nor digit.
pub(super) fn everyone_ranges(text: &str, previous: Option<char>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut previous = previous;
    while let Some(character) = text[cursor..].chars().next() {
        let starts = character == '@' && previous.is_none_or(char::is_whitespace);
        let after = cursor + character.len_utf8();
        let matched = starts
            .then(|| prefix_len(&text[after..], EVERYONE_MENTION))
            .flatten();
        if let Some(length) = matched {
            out.push(cursor..after + length);
            cursor = after + length;
            previous = text[..cursor].chars().next_back();
        } else {
            cursor = after;
            previous = Some(character);
        }
    }
    out
}

/// Does `rest` start with `word`, ignoring case, followed by the end or a
/// character that is neither letter nor digit? Returns the matching
/// length in `rest`, in bytes.
fn prefix_len(rest: &str, word: &str) -> Option<usize> {
    let mut text = rest.char_indices();
    let mut end = 0;
    for wanted in word.chars() {
        let (index, character) = text.next()?;
        if !character.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        end = index + character.len_utf8();
    }
    let bounded = rest[end..]
        .chars()
        .next()
        .is_none_or(|next| !next.is_alphanumeric());
    bounded.then_some(end)
}

/// Nicknames proposed under the composer, the chosen one marked (F113).
pub(super) fn suggestions(proposed: Option<Proposed<'_>>) -> Vec<SuggestionView> {
    let Some(proposed) = proposed else {
        return Vec::new();
    };
    proposed
        .names
        .iter()
        .enumerate()
        .map(|(index, name)| SuggestionView {
            label: format!("@{name}"),
            help: None,
            selected: index == proposed.selected,
            intent: Intent::PickSuggestion(index),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        everyone_ranges(text, None)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    /// F114: `@all` is still found in the text, alone; no nickname is.
    #[test]
    fn everyone_is_found_in_the_text() {
        assert_eq!(found("salut @tous, et @Tous!"), ["@tous", "@Tous"]);
        // Neither in the middle of a word, nor followed by a letter.
        assert!(found("moi@tous @toussaint @bob").is_empty());
        assert!(found("").is_empty());
        // The preceding character, coming from a neighbouring piece, counts.
        assert!(everyone_ranges("@tous", Some('x')).is_empty());
        assert_eq!(everyone_ranges("@tous", Some(' ')).first(), Some(&(0..5)));
    }

    /// F112, F114: a span is highlighted when its member is in the
    /// mentions; with `@all`, none is.
    #[test]
    fn a_span_is_highlighted_only_when_its_member_is_mentioned() {
        let (alice, bob) = (UserId::new(1).unwrap(), UserId::new(2).unwrap());
        let users = disvoice_protocol::MentionedUsers::new(vec![alice]).unwrap();
        let some = MentionSet::Users { users };
        assert!(is_mentioned(&some, alice));
        assert!(!is_mentioned(&some, bob));
        assert!(!is_mentioned(&MentionSet::Everyone, alice));
    }

    /// F113: the list shows each nickname and the chosen one.
    #[test]
    fn suggestions_mark_the_selected_name() {
        let proposed = Proposed {
            names: vec!["bob", "Béa"],
            selected: 1,
        };
        let views = suggestions(Some(proposed));
        assert_eq!(views.len(), 2);
        assert_eq!(views[1].label, "@Béa");
        assert!(views[1].selected && !views[0].selected);
        assert_eq!(views[0].intent, Intent::PickSuggestion(0));
        assert!(suggestions(None).is_empty());
    }
}
