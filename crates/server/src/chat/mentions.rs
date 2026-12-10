//! Resolution of the mentions of a message (F112, F114, F116), in pure
//! logic: from the text, the known nicknames, the author's right to
//! mention everyone and who can read the message, says who is
//! mentioned.
//!
//! An `@` at the start of the text or after a blank, followed by a known nickname,
//! mentions that user. The comparison ignores case and keeps the
//! longest matching nickname (a nickname may contain spaces);
//! the nickname must be followed by the end of the text or a character that is
//! neither a letter nor a digit. `@tous` takes precedence over a user named
//! "tous". An `@` written in code, inline or in a block, mentions
//! nobody (F198): the code ranges come from `disvoice_text`.

use disvoice_protocol::{
    EVERYONE_MENTION, MAX_MENTIONS, MentionSet, MentionedUsers, Nickname, UserId,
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

/// Mentions of the message `body` written by `author`. `may_mention_everyone`:
/// the author has the right to write `@tous` (admin); for a member, it is
/// ordinary text. The author is never mentioned, nor a user who
/// cannot read the message; beyond `MAX_MENTIONS` users,
/// or `MAX_MENTION_STARTS` `@`, the rest stays text.
pub(crate) fn resolve(
    body: &str,
    author: UserId,
    may_mention_everyone: bool,
    known: &[Mentionable<'_>],
) -> MentionSet {
    let mut candidates = vec![Folded::new(Target::Everyone, EVERYONE_MENTION)];
    candidates.extend(
        known
            .iter()
            .map(|user| Folded::new(Target::User(*user), user.nickname.as_str())),
    );
    let mut users: Vec<UserId> = Vec::new();
    for rest in mention_starts(body).take(MAX_MENTION_STARTS) {
        match longest_target(rest, &candidates) {
            Some(Target::Everyone) if may_mention_everyone => return MentionSet::Everyone,
            Some(Target::User(user))
                if user.can_read && user.user_id != author && !users.contains(&user.user_id) =>
            {
                users.push(user.user_id);
                if users.len() == MAX_MENTIONS {
                    break;
                }
            }
            Some(Target::Everyone | Target::User(_)) | None => {}
        }
    }
    // Without duplicates and bounded by construction.
    MentionedUsers::new(users)
        .map_or_else(|_| MentionSet::none(), |users| MentionSet::Users { users })
}

/// Text following each `@` placed at the start of the text or after a blank, and
/// followed by something other than a blank (no nickname starts with a blank).
/// An `@` falling in a code range (`text::code_ranges`) mentions
/// nobody (F198), whatever the channel setting.
fn mention_starts(body: &str) -> impl Iterator<Item = &str> {
    let code = disvoice_text::code_ranges(body);
    let mut previous: Option<char> = None;
    body.char_indices().filter_map(move |(index, character)| {
        let starts = character == '@'
            && previous.is_none_or(char::is_whitespace)
            && !code.iter().any(|range| range.contains(&index));
        previous = Some(character);
        let rest = &body[index + character.len_utf8()..];
        let worth = rest
            .chars()
            .next()
            .is_some_and(|next| !next.is_whitespace());
        (starts && worth).then_some(rest)
    })
}

/// Longest nickname (or `tous`, first candidate) at the start of `rest`; at
/// equal length, the first candidate wins.
fn longest_target<'a>(rest: &str, candidates: &[Folded<'a>]) -> Option<Target<'a>> {
    let mut best: Option<(usize, Target<'a>)> = None;
    for candidate in candidates {
        if let Some(length) = starts_with_folded(rest, &candidate.word)
            && best.is_none_or(|(longest, _)| length > longest)
        {
            best = Some((length, candidate.target));
        }
    }
    best.map(|(_, target)| target)
}

/// Does `rest` start with `word` (already in lowercase), ignoring
/// case, followed by the end of the text or a character that is neither
/// letter nor digit? Returns the length of `word`. No allocation.
fn starts_with_folded(rest: &str, word: &[char]) -> Option<usize> {
    let mut text = rest.chars();
    let mut wanted = word.iter();
    while !wanted.as_slice().is_empty() {
        let character = text.next()?;
        for lower in character.to_lowercase() {
            if wanted.next() != Some(&lower) {
                return None;
            }
        }
    }
    let bounded = text.next().is_none_or(|next| !next.is_alphanumeric());
    bounded.then_some(word.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn nick(text: &str) -> Nickname {
        Nickname::new(text).unwrap()
    }

    fn users(ids: &[u64]) -> MentionSet {
        let ids = ids.iter().map(|id| user(*id)).collect();
        MentionSet::Users {
            users: MentionedUsers::new(ids).unwrap(),
        }
    }

    /// alice (1), bob (2), "Jean Paul" (3), "jean" (4), "tous" (5);
    /// carol (6) cannot read the message.
    fn directory(names: &[Nickname]) -> Vec<Mentionable<'_>> {
        names
            .iter()
            .enumerate()
            .map(|(index, nickname)| Mentionable {
                user_id: user(index as u64 + 1),
                nickname,
                can_read: index != 5,
            })
            .collect()
    }

    fn names() -> Vec<Nickname> {
        ["alice", "bob", "Jean Paul", "jean", "tous", "carol"]
            .map(nick)
            .to_vec()
    }

    #[test]
    fn nicknames_are_found_ignoring_case_and_after_a_blank() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(resolve("@ALICE salut", author, false, &known), users(&[1]));
        assert_eq!(
            resolve("salut @bob, ça va ?", author, false, &known),
            users(&[2])
        );
        assert_eq!(resolve("courriel@alice", author, false, &known), users(&[]));
        assert_eq!(resolve("@alicex", author, false, &known), users(&[]));
        assert_eq!(
            resolve("@alice @alice @bob", author, false, &known),
            users(&[1, 2])
        );
        assert_eq!(resolve("rien à voir", author, false, &known), users(&[]));
    }

    /// A nickname with spaces, and the longest matching nickname.
    #[test]
    fn longest_nickname_wins_and_may_contain_spaces() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(
            resolve("@jean paul viens", author, false, &known),
            users(&[3])
        );
        assert_eq!(resolve("@jean pierre", author, false, &known), users(&[4]));
    }

    /// F114: `@tous` from an admin mentions everyone; from a member, it
    /// mentions nobody, not even the user "tous".
    #[test]
    fn everyone_is_reserved_to_admins_and_beats_a_user_named_tous() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(
            resolve("@tous réunion", author, true, &known),
            MentionSet::Everyone
        );
        assert_eq!(
            resolve("@Tous et @bob", author, true, &known),
            MentionSet::Everyone
        );
        assert_eq!(resolve("@tous réunion", author, false, &known), users(&[]));
        assert_eq!(resolve("@tous et @bob", author, false, &known), users(&[2]));
    }

    /// F116: neither the author, nor a user who cannot read.
    #[test]
    fn author_and_unreadable_users_are_excluded() {
        let names = names();
        let known = directory(&names);
        assert_eq!(
            resolve("@alice moi-même", user(1), false, &known),
            users(&[])
        );
        assert_eq!(
            resolve("@carol tu lis ?", user(9), false, &known),
            users(&[])
        );
    }

    /// F198: a `@nickname` or a `@tous` in code, inline or in a
    /// block, mentions nobody; the rest of the message does.
    #[test]
    fn mentions_in_code_are_inactive() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(resolve("`@alice`", author, false, &known), users(&[]));
        assert_eq!(
            resolve("voir `x @alice` et @bob", author, false, &known),
            users(&[2])
        );
        assert_eq!(
            resolve("```\n@alice @tous\n```\n@bob", author, true, &known),
            users(&[2])
        );
        assert_eq!(resolve("`ping @tous`", author, true, &known), users(&[]));
        // Backtick without closing: no code, the mention counts.
        assert_eq!(resolve("` @alice", author, false, &known), users(&[1]));
    }

    #[test]
    fn mentions_are_bounded() {
        let names: Vec<Nickname> = (0..=MAX_MENTIONS)
            .map(|i| nick(&format!("u{i:02}")))
            .collect();
        let known: Vec<Mentionable<'_>> = names
            .iter()
            .enumerate()
            .map(|(index, nickname)| Mentionable {
                user_id: user(index as u64 + 1),
                nickname,
                can_read: true,
            })
            .collect();
        let body: String = names.iter().map(|name| format!("@{name} ")).collect();
        let MentionSet::Users { users } = resolve(&body, user(999), false, &known) else {
            panic!("no @tous");
        };
        assert_eq!(users.as_slice().len(), MAX_MENTIONS);
    }

    /// Worst case: a message of 2000 characters made of `@a ` facing 5000
    /// nicknames that all start with "a"; the work is bounded by
    /// `MAX_MENTION_STARTS`, without allocation per comparison.
    #[test]
    fn worst_case_work_is_bounded() {
        let names: Vec<Nickname> = (0..5000).map(|i| nick(&format!("a{i:04}"))).collect();
        let known: Vec<Mentionable<'_>> = names
            .iter()
            .enumerate()
            .map(|(index, nickname)| Mentionable {
                user_id: user(index as u64 + 1),
                nickname,
                can_read: true,
            })
            .collect();
        let body = "@a ".repeat(666);
        assert_eq!(mention_starts(&body).count(), 666);
        let started = std::time::Instant::now();
        assert_eq!(
            resolve(&body, user(9999), false, &known),
            MentionSet::none()
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        // Beyond `MAX_MENTION_STARTS` `@`, the rest stays text.
        let late = format!("{}@a0001", "@x ".repeat(MAX_MENTION_STARTS));
        assert_eq!(
            resolve(&late, user(9999), false, &known),
            MentionSet::none()
        );
    }
}
