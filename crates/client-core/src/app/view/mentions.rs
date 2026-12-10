//! Mentions on screen: `@nickname` highlighted in a message (F112),
//! message that mentions me highlighted (F115), nicknames proposed under the
//! composer (F113). Who is mentioned comes from the server (`mentions` of the
//! message): only the nicknames it retained are highlighted.

use std::collections::HashMap;
use std::ops::Range;

use disvoice_protocol::{ChannelId, ChatMessage, EVERYONE_MENTION, MentionSet, UserId};

use super::super::composer::Proposed;
use super::super::intent::Intent;
use super::SuggestionView;
use crate::state::ServerState;

/// Nicknames known to the client in a channel: online users and
/// authors of the loaded messages. Borrowed from the state: no copy.
pub(super) fn known_nicknames(state: &ServerState, channel: ChannelId) -> HashMap<UserId, &str> {
    let mut known: HashMap<UserId, &str> = state
        .messages(channel)
        .into_iter()
        .map(|message| (message.author_id, message.author_nickname.as_str()))
        .collect();
    known.extend(
        state
            .users()
            .iter()
            .map(|user| (user.user_id, user.nickname.as_str())),
    );
    known
}

/// Nicknames of the mentions retained by the server, known to the client; a
/// mentioned user whose nickname is unknown stays text. With `@all`, the
/// server does not give the list of the mentioned: only `@all` is
/// highlighted, a neighbouring `@nickname` stays text for lack of knowing whether the
/// server retained it.
pub(super) fn mentioned_names<'a>(
    message: &ChatMessage,
    known: &HashMap<UserId, &'a str>,
) -> Vec<&'a str> {
    match &message.mentions {
        MentionSet::Everyone => vec![EVERYONE_MENTION],
        MentionSet::Users { users } => users
            .as_slice()
            .iter()
            .filter_map(|user| known.get(user).copied())
            .collect(),
    }
}

/// Ranges of `text` (in bytes) to highlight: each `@name` at the
/// start of the text or after a blank (`previous`: character that precedes
/// `text` on its line), ignoring case, followed by the end of the
/// text or a character that is neither letter nor digit, the longest
/// name winning.
pub(super) fn mention_ranges(
    text: &str,
    names: &[&str],
    previous: Option<char>,
) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut previous = previous;
    while let Some(character) = text[cursor..].chars().next() {
        let starts = character == '@' && previous.is_none_or(char::is_whitespace);
        let after = cursor + character.len_utf8();
        let matched = starts.then(|| longest(&text[after..], names)).flatten();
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

/// Length, in bytes of `rest`, of the longest name it starts with.
fn longest(rest: &str, names: &[&str]) -> Option<usize> {
    names.iter().filter_map(|name| prefix_len(rest, name)).max()
}

/// Does `rest` start with `name`, ignoring case, followed
/// by the end or a character that is neither letter nor digit? Returns the
/// matching length in `rest`, in bytes.
fn prefix_len(rest: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut text = rest.char_indices();
    let mut end = 0;
    for wanted in name.chars() {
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
            selected: index == proposed.selected,
            intent: Intent::PickSuggestion(index),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown<'a>(text: &'a str, names: &[&str]) -> Vec<&'a str> {
        mention_ranges(text, names, None)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    /// F112: the retained mentions are highlighted, the rest is not.
    #[test]
    fn mentions_are_cut_out_of_the_text() {
        let names = ["Jean Pierre", "jean", "bob"];
        assert_eq!(
            shown("salut @jean pierre, et @Bob!", &names),
            ["@jean pierre", "@Bob"]
        );
        // Neither in the middle of a word, nor followed by a letter, nor for an unknown.
        assert!(shown("moi@bob @bobby @carol", &names).is_empty());
        assert!(shown("@tous", &names).is_empty());
        assert_eq!(shown("@tous", &[EVERYONE_MENTION]), ["@tous"]);
        assert!(shown("", &names).is_empty());
        // The preceding character, coming from a neighbouring piece, counts.
        assert!(mention_ranges("@bob", &names, Some('x')).is_empty());
        assert_eq!(shown("@bob", &names), ["@bob"]);
        let ranges = mention_ranges("@bob", &names, Some(' '));
        assert_eq!((ranges.len(), ranges.first()), (1, Some(&(0..4))));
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
