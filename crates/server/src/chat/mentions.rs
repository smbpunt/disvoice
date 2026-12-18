//! Resolution of the mentions of a message (F112, F114, F116, F281), in pure
//! logic: from the text, the known nicknames, the author's right to
//! mention everyone and who can read the message, says who is
//! mentioned and where each `@nickname` stands in the text.
//!
//! An `@` at the start of the text or after a blank, followed by a known nickname,
//! designates that user. The comparison ignores case and keeps the
//! longest matching nickname (a nickname may contain spaces);
//! the nickname must be followed by the end of the text or a character that is
//! neither a letter nor a digit. `@tous` takes precedence over a user named
//! "tous". An `@` written in code, inline or in a block, designates
//! nobody (F198): the code ranges come from `disvoice_text`.
//!
//! Each designation gives a span (F281), whether it counts as a mention or
//! not (the author, a user who cannot read, beyond `MAX_MENTIONS`, next to
//! an `@tous`). The span keeps the identity, never the nickname.

use disvoice_protocol::{
    EVERYONE_MENTION, MAX_MENTION_SPANS, MAX_MENTIONS, MentionSet, MentionedUsers, Nickname,
    SpanLength, SpanStart, UserId,
};

/// User known to the server, candidate for a mention.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mentionable<'a> {
    /// User.
    pub(crate) user_id: UserId,
    /// Their nickname.
    pub(crate) nickname: &'a Nickname,
    /// Can they read the message (reserved channel, "since
    /// arrival" history)? Otherwise, they are not mentioned.
    pub(crate) can_read: bool,
}

/// Place of an `@nickname` in the text, `@` included, in code points, and
/// the identity it designates (F281, F282).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpanPlace {
    /// First character, `@` included.
    pub(crate) start: SpanStart,
    /// Number of characters.
    pub(crate) length: SpanLength,
    /// Designated identity.
    pub(crate) user_id: UserId,
}

/// What the text of a message designates: its mentions, and the spans of
/// its `@nickname`, by increasing `start`, at most `MAX_MENTION_SPANS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Resolution {
    /// Who is mentioned (F112, F114, F116).
    pub(crate) mentions: MentionSet,
    /// Where each designated identity is written (F281).
    pub(crate) spans: Vec<SpanPlace>,
}

impl Resolution {
    /// Nothing designated (no text, or no `@`).
    pub(crate) fn none() -> Self {
        Self {
            mentions: MentionSet::none(),
            spans: Vec::new(),
        }
    }
}

/// What an `@` designates.
#[derive(Debug, Clone, Copy)]
enum Target<'a> {
    Everyone,
    User(Mentionable<'a>),
}

/// Maximum number of `@` examined per message: the work stays bounded
/// whatever the text (a message of 2000 characters can have
/// 1000 of them), on the single database thread.
pub(crate) const MAX_MENTION_STARTS: usize = 2 * MAX_MENTIONS;

// Each examined `@` gives at most one span: bounding the `@` bounds the
// spans of a message by `MAX_MENTION_SPANS`.
const _: () = assert!(MAX_MENTION_STARTS <= MAX_MENTION_SPANS);

/// Nickname in lowercase, computed once per message.
struct Folded<'a> {
    target: Target<'a>,
    word: Vec<char>,
}

impl<'a> Folded<'a> {
    fn new(target: Target<'a>, word: &str) -> Self {
        Self {
            target,
            word: word.chars().flat_map(char::to_lowercase).collect(),
        }
    }
}

/// An `@` that may start a designation: its place in code points and the
/// text that follows it.
struct Start<'t> {
    position: usize,
    rest: &'t str,
}

/// Mentions and spans of the message `body` written by `author`.
/// `may_mention_everyone`: the author has the right to write `@tous`
/// (admin); for a member, it is ordinary text. The author is never
/// mentioned, nor a user who cannot read the message, but both get a span.
/// The text is read from left to right: an `@` inside the previous span (a
/// nickname may hold `@` and spaces) is not examined. Once `MAX_MENTIONS`
/// users are mentioned, nothing more is mentioned, `@tous` included: only
/// the spans go on. Beyond `MAX_MENTION_STARTS` `@`, the rest stays text.
pub(crate) fn resolve(
    body: &str,
    author: UserId,
    may_mention_everyone: bool,
    known: &[Mentionable<'_>],
) -> Resolution {
    let mut candidates = vec![Folded::new(Target::Everyone, EVERYONE_MENTION)];
    candidates.extend(
        known
            .iter()
            .map(|user| Folded::new(Target::User(*user), user.nickname.as_str())),
    );
    let mut found = Found::default();
    let mut covered = 0;
    for start in mention_starts(body).take(MAX_MENTION_STARTS) {
        if start.position < covered {
            continue;
        }
        match longest_target(start.rest, &candidates) {
            Some((_, Target::Everyone)) => found.everyone(may_mention_everyone),
            Some((length, Target::User(user))) => {
                covered = start.position + length + 1;
                found.user(start.position, length, user, author);
            }
            None => {}
        }
    }
    found.into_resolution()
}

/// What `resolve` has found so far.
#[derive(Default)]
struct Found {
    everyone: bool,
    users: Vec<UserId>,
    spans: Vec<SpanPlace>,
}

impl Found {
    /// Mentions are closed: `@tous` found, or `MAX_MENTIONS` users.
    fn closed(&self) -> bool {
        self.everyone || self.users.len() == MAX_MENTIONS
    }

    /// `@tous`, which only an admin may write (F114).
    fn everyone(&mut self, allowed: bool) {
        if allowed && !self.closed() {
            self.everyone = true;
        }
    }

    /// `@nickname` of `user` at `position`: always a span, a mention if
    /// it counts and mentions are still open (F116).
    fn user(&mut self, position: usize, length: usize, user: Mentionable<'_>, author: UserId) {
        self.spans.extend(span_at(position, length, user.user_id));
        let counts = user.can_read && user.user_id != author;
        if counts && !self.closed() && !self.users.contains(&user.user_id) {
            self.users.push(user.user_id);
        }
    }

    fn into_resolution(self) -> Resolution {
        let mentions = if self.everyone {
            MentionSet::Everyone
        } else {
            // Without duplicates and bounded by construction.
            MentionedUsers::new(self.users)
                .map_or_else(|_| MentionSet::none(), |users| MentionSet::Users { users })
        };
        Resolution {
            mentions,
            spans: self.spans,
        }
    }
}

/// Span of the `@` at `position` followed by `length` characters of
/// nickname. Within a message of `MAX_MESSAGE_CHARS`, it always fits the
/// bounds of the protocol.
fn span_at(position: usize, length: usize, user_id: UserId) -> Option<SpanPlace> {
    let start = SpanStart::new(u64::try_from(position).ok()?).ok()?;
    let length = SpanLength::new(u64::try_from(length + 1).ok()?).ok()?;
    Some(SpanPlace {
        start,
        length,
        user_id,
    })
}

/// Each `@` placed at the start of the text or after a blank, and
/// followed by something other than a blank (no nickname starts with a blank).
/// An `@` falling in a code range (`text::code_ranges`) designates
/// nobody (F198), whatever the channel setting.
fn mention_starts(body: &str) -> impl Iterator<Item = Start<'_>> {
    let code = disvoice_text::code_ranges(body);
    let mut previous: Option<char> = None;
    body.char_indices()
        .enumerate()
        .filter_map(move |(position, (index, character))| {
            let starts = character == '@'
                && previous.is_none_or(char::is_whitespace)
                && !code.iter().any(|range| range.contains(&index));
            previous = Some(character);
            let rest = &body[index + character.len_utf8()..];
            let worth = rest
                .chars()
                .next()
                .is_some_and(|next| !next.is_whitespace());
            (starts && worth).then_some(Start { position, rest })
        })
}

/// Longest nickname (or `tous`, first candidate) at the start of `rest`,
/// with the number of characters of `rest` it covers; at equal length, the
/// first candidate wins.
fn longest_target<'a>(rest: &str, candidates: &[Folded<'a>]) -> Option<(usize, Target<'a>)> {
    let mut best: Option<(usize, Target<'a>)> = None;
    for candidate in candidates {
        if let Some(length) = starts_with_folded(rest, &candidate.word)
            && best.is_none_or(|(longest, _)| length > longest)
        {
            best = Some((length, candidate.target));
        }
    }
    best
}

/// Does `rest` start with `word` (already in lowercase), ignoring
/// case, followed by the end of the text or a character that is neither
/// letter nor digit? Returns the number of characters of `rest` that
/// match. No allocation.
fn starts_with_folded(rest: &str, word: &[char]) -> Option<usize> {
    let mut text = rest.chars();
    let mut wanted = word.iter();
    let mut consumed = 0;
    while !wanted.as_slice().is_empty() {
        let character = text.next()?;
        consumed += 1;
        for lower in character.to_lowercase() {
            if wanted.next() != Some(&lower) {
                return None;
            }
        }
    }
    let bounded = text.next().is_none_or(|next| !next.is_alphanumeric());
    bounded.then_some(consumed)
}

#[cfg(test)]
mod tests;
