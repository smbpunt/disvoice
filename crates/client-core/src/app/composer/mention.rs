//! Mention autocompletion (F113), in pure logic: typing `@` offers
//! the nicknames, filtered as you type; the arrows choose, Enter or
//! Tab validates, Escape closes the list.
//!
//! The mention being typed is the last `@` before the cursor, at the
//! start of the text or after a blank, and everything that separates it from the cursor:
//! a nickname can contain spaces. The client only offers
//! text: it is the server that decides who is mentioned (F112).

use disvoice_protocol::MAX_NICKNAME_CHARS;

/// Maximum number of nicknames offered at a time.
pub(crate) const MAX_SUGGESTIONS: usize = 8;

/// Mention being typed: place of the `@` in the draft (in bytes)
/// and text typed between it and the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Typed<'a> {
    pub(crate) at: usize,
    pub(crate) text: &'a str,
}

impl Typed<'_> {
    /// End of the typed mention: the cursor place, in bytes.
    fn end(self) -> usize {
        self.at + 1 + self.text.len()
    }
}

/// Mention being typed just before the cursor `caret` (in bytes),
/// if there is one.
pub(crate) fn typed(draft: &str, caret: usize) -> Option<Typed<'_>> {
    let draft = draft.get(..caret)?;
    let at = draft.rfind('@')?;
    let before = draft[..at].chars().next_back();
    if before.is_some_and(|character| !character.is_whitespace()) {
        return None;
    }
    let text = &draft[at + 1..];
    let fits = text.chars().count() <= MAX_NICKNAME_CHARS;
    let starts = text
        .chars()
        .next()
        .is_none_or(|first| !first.is_whitespace());
    (fits && starts).then_some(Typed { at, text })
}

/// Nicknames that start with `typed`, ignoring case, sorted
/// on their lowercase, without duplicates, [`MAX_SUGGESTIONS`] at most.
pub(crate) fn filter<'a>(candidates: &'a [String], typed: &str) -> Vec<&'a str> {
    let wanted = typed.to_lowercase();
    let mut found: Vec<(String, &str)> = candidates
        .iter()
        .map(|name| (name.to_lowercase(), name.as_str()))
        .filter(|(lower, _)| lower.starts_with(&wanted))
        .collect();
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    found
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(_, name)| name)
        .collect()
}

/// Rule: a mention already typed in full, that is, a known nickname
/// followed by a blank ("@bob le" when "bob" is known), does not reopen
/// the list by itself, even if a longer nickname starts the same way
/// ("bob le bricoleur"): Enter then sends the message as is
/// instead of completing by surprise. For the longer nickname, it is chosen
/// in the list opened by "@bob".
pub(crate) fn settled(candidates: &[String], typed: &str) -> bool {
    let typed = typed.to_lowercase();
    candidates.iter().any(|name| {
        typed
            .strip_prefix(&name.to_lowercase())
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
    })
}

/// Draft once the nickname is chosen, and the new cursor place:
/// the mention typed before the cursor is replaced by `@nickname` followed
/// by a space (the one that already follows, if there is one), the rest of the text
/// is kept and the cursor moves after the space.
pub(crate) fn complete(draft: &str, typed: Typed<'_>, nickname: &str) -> (String, usize) {
    let rest = &draft[typed.end()..];
    let blank = rest.chars().next().filter(|next| next.is_whitespace());
    let space = if blank.is_some() { "" } else { " " };
    let completed = format!("{}@{nickname}{space}{rest}", &draft[..typed.at]);
    let caret = typed.at + 1 + nickname.len() + blank.map_or(1, char::len_utf8);
    (completed, caret)
}

/// State of the offered list: chosen nickname, list closed by Escape.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Suggestions {
    selected: usize,
    dismissed: bool,
}

impl Suggestions {
    /// New keystroke: the list reopens on the first nickname.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Escape: the list closes until the next keystroke.
    pub(crate) fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// Was the list closed by Escape?
    pub(crate) fn dismissed(self) -> bool {
        self.dismissed
    }

    /// Place of the chosen nickname among `count` offered.
    pub(crate) fn selected(self, count: usize) -> usize {
        self.selected.min(count.saturating_sub(1))
    }

    /// Up arrow: previous nickname, the last after the first.
    pub(crate) fn previous(&mut self, count: usize) {
        let current = self.selected(count);
        self.selected = if current == 0 {
            count.saturating_sub(1)
        } else {
            current - 1
        };
    }

    /// Down arrow: next nickname, the first after the last.
    pub(crate) fn next(&mut self, count: usize) {
        let current = self.selected(count);
        self.selected = if current + 1 >= count { 0 } else { current + 1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// F113: `@` at the start of the text or after a blank opens the search,
    /// not in the middle of a word (an email address).
    #[test]
    fn a_mention_starts_after_a_blank() {
        fn at_end(draft: &str) -> Option<(usize, &str)> {
            typed(draft, draft.len()).map(|typed| (typed.at, typed.text))
        }
        assert_eq!(at_end("@"), Some((0, "")));
        assert_eq!(at_end("salut @Je"), Some((6, "Je")));
        assert_eq!(at_end("moi@exemple.org"), None);
        assert_eq!(at_end("sans arobase"), None);
        assert_eq!(at_end("@ blanc"), None);
        // A nickname with spaces stays in progress.
        assert_eq!(at_end("@jean pi"), Some((0, "jean pi")));
        let long = format!("@{}", "a".repeat(MAX_NICKNAME_CHARS + 1));
        assert_eq!(at_end(&long), None);
    }

    /// F113: the mention in progress is the one before the cursor, not that of
    /// the end of the draft.
    #[test]
    fn the_mention_in_progress_is_the_one_at_the_caret() {
        let draft = "@bo et la suite @carol";
        assert_eq!(typed(draft, 0), None);
        assert_eq!(typed(draft, 3).map(|typed| typed.text), Some("bo"));
        assert_eq!(typed(draft, 9).map(|typed| typed.text), Some("bo et la"));
        assert_eq!(
            typed(draft, draft.len()).map(|typed| typed.text),
            Some("carol")
        );
        // Cursor outside the text or in the middle of a character: nothing.
        assert_eq!(typed("é", 1), None);
        assert_eq!(typed("@a", 9), None);
    }

    /// F113: a known nickname typed in full then a blank closes the mention,
    /// even if a longer nickname starts the same way.
    #[test]
    fn a_known_nickname_followed_by_a_blank_is_settled() {
        let candidates = names(&["bob", "bob le bricoleur"]);
        assert!(settled(&candidates, "bob le"));
        assert!(settled(&candidates, "BOB "));
        assert!(!settled(&candidates, "bob"));
        assert!(!settled(&candidates, "bobby le"));
        assert!(!settled(&names(&["bob le bricoleur"]), "bob le"));
    }

    /// F113: filter as you type, case-insensitive, nickname with spaces included.
    #[test]
    fn candidates_are_filtered_as_you_type() {
        let candidates = names(&["bob", "Jean Pierre", "jean", "Béa", "bob", "carol"]);
        assert_eq!(
            filter(&candidates, ""),
            ["bob", "Béa", "carol", "jean", "Jean Pierre"]
        );
        assert_eq!(filter(&candidates, "JE"), ["jean", "Jean Pierre"]);
        assert_eq!(filter(&candidates, "jean p"), ["Jean Pierre"]);
        assert_eq!(filter(&candidates, "bé"), ["Béa"]);
        assert!(filter(&candidates, "jean pierre ").is_empty());
        let many: Vec<String> = (0..20).map(|index| format!("u{index:02}")).collect();
        assert_eq!(filter(&many, "u").len(), MAX_SUGGESTIONS);
    }

    #[test]
    fn completing_replaces_the_typed_mention() {
        let draft = "salut @jean p";
        let typed_at_end = typed(draft, draft.len()).unwrap();
        assert_eq!(
            complete(draft, typed_at_end, "Jean Pierre"),
            ("salut @Jean Pierre ".to_owned(), 19)
        );
        // In the middle of the text: the rest is kept, without a double space.
        let draft = "@bo et toi";
        let (completed, caret) = complete(draft, typed(draft, 3).unwrap(), "bob");
        assert_eq!(completed, "@bob et toi");
        assert_eq!(&completed[caret..], "et toi");
        let draft = "@bo,";
        let (completed, caret) = complete(draft, typed(draft, 3).unwrap(), "bob");
        assert_eq!((completed.as_str(), caret), ("@bob ,", 5));
    }

    /// F113: the arrows wrap around the list.
    #[test]
    fn arrows_wrap_around_the_list() {
        let mut list = Suggestions::default();
        assert_eq!(list.selected(3), 0);
        list.previous(3);
        assert_eq!(list.selected(3), 2);
        list.next(3);
        assert_eq!(list.selected(3), 0);
        list.next(3);
        assert_eq!(list.selected(3), 1);
        // The list shortens: the choice stays inside.
        assert_eq!(list.selected(1), 0);
        list.dismiss();
        assert!(list.dismissed());
        list.reset();
        assert_eq!((list.selected(3), list.dismissed()), (0, false));
    }
}
