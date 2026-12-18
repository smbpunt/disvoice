use disvoice_protocol::{MentionSpan, MentionSpans};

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

/// Spans as (start, length, user).
fn places(resolution: &Resolution) -> Vec<(u64, u64, u64)> {
    resolution
        .spans
        .iter()
        .map(|span| (span.start.get(), span.length.get(), span.user_id.get()))
        .collect()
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

fn mentions(body: &str, author: u64, everyone: bool, known: &[Mentionable<'_>]) -> MentionSet {
    resolve(body, user(author), everyone, known).mentions
}

#[test]
fn nicknames_are_found_ignoring_case_and_after_a_blank() {
    let names = names();
    let known = directory(&names);
    assert_eq!(mentions("@ALICE salut", 9, false, &known), users(&[1]));
    assert_eq!(
        mentions("salut @bob, ça va ?", 9, false, &known),
        users(&[2])
    );
    assert_eq!(mentions("courriel@alice", 9, false, &known), users(&[]));
    assert_eq!(mentions("@alicex", 9, false, &known), users(&[]));
    assert_eq!(
        mentions("@alice @alice @bob", 9, false, &known),
        users(&[1, 2])
    );
    assert_eq!(mentions("rien à voir", 9, false, &known), users(&[]));
}

/// A nickname with spaces, and the longest matching nickname.
#[test]
fn longest_nickname_wins_and_may_contain_spaces() {
    let names = names();
    let known = directory(&names);
    assert_eq!(mentions("@jean paul viens", 9, false, &known), users(&[3]));
    assert_eq!(mentions("@jean pierre", 9, false, &known), users(&[4]));
}

/// F114: `@tous` from an admin mentions everyone; from a member, it
/// mentions nobody, not even the user "tous".
#[test]
fn everyone_is_reserved_to_admins_and_beats_a_user_named_tous() {
    let names = names();
    let known = directory(&names);
    assert_eq!(
        mentions("@tous réunion", 9, true, &known),
        MentionSet::Everyone
    );
    assert_eq!(
        mentions("@Tous et @bob", 9, true, &known),
        MentionSet::Everyone
    );
    assert_eq!(
        mentions("@bob puis @tous", 9, true, &known),
        MentionSet::Everyone
    );
    assert_eq!(mentions("@tous réunion", 9, false, &known), users(&[]));
    assert_eq!(mentions("@tous et @bob", 9, false, &known), users(&[2]));
}

/// F116: neither the author, nor a user who cannot read.
#[test]
fn author_and_unreadable_users_are_excluded() {
    let names = names();
    let known = directory(&names);
    assert_eq!(mentions("@alice moi-même", 1, false, &known), users(&[]));
    assert_eq!(mentions("@carol tu lis ?", 9, false, &known), users(&[]));
}

/// F198: a `@nickname` or a `@tous` in code, inline or in a
/// block, mentions nobody; the rest of the message does.
#[test]
fn mentions_in_code_are_inactive() {
    let names = names();
    let known = directory(&names);
    assert_eq!(mentions("`@alice`", 9, false, &known), users(&[]));
    assert_eq!(
        mentions("voir `x @alice` et @bob", 9, false, &known),
        users(&[2])
    );
    assert_eq!(
        mentions("```\n@alice @tous\n```\n@bob", 9, true, &known),
        users(&[2])
    );
    assert_eq!(mentions("`ping @tous`", 9, true, &known), users(&[]));
    // Backtick without closing: no code, the mention counts.
    assert_eq!(mentions("` @alice", 9, false, &known), users(&[1]));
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
    let resolution = resolve(&body, user(999), false, &known);
    let MentionSet::Users { users } = resolution.mentions else {
        panic!("no @tous");
    };
    assert_eq!(users.as_slice().len(), MAX_MENTIONS);
    // The 51st user is not mentioned, but keeps their span.
    assert_eq!(resolution.spans.len(), MAX_MENTIONS + 1);
    // As before T104: once 50 users are mentioned, `@tous` mentions
    // nobody more; before them, it still wins.
    let late = format!("{body}@tous");
    let resolution = resolve(&late, user(999), true, &known);
    let MentionSet::Users { users } = resolution.mentions else {
        panic!("@tous after 50 users must not mention everyone");
    };
    assert_eq!(users.as_slice().len(), MAX_MENTIONS);
    let early = format!("@tous {body}");
    let resolution = resolve(&early, user(999), true, &known);
    assert_eq!(resolution.mentions, MentionSet::Everyone);
    assert_eq!(resolution.spans.len(), MAX_MENTIONS + 1);
}

/// A nickname may hold `@` and spaces: an `@` inside the previous span is
/// not examined, so that spans never overlap (left to right, the longest
/// nickname wins).
#[test]
fn an_at_inside_a_span_is_not_examined() {
    let names = [nick("ab @cd"), nick("cd")];
    let known: Vec<Mentionable<'_>> = names
        .iter()
        .enumerate()
        .map(|(index, nickname)| Mentionable {
            user_id: user(index as u64 + 1),
            nickname,
            can_read: true,
        })
        .collect();
    let resolution = resolve("@ab @cd", user(9), false, &known);
    assert_eq!(resolution.mentions, users(&[1]));
    assert_eq!(places(&resolution), [(0, 7, 1)]);
    let after = resolve("@ab @cd @cd", user(9), false, &known);
    assert_eq!(after.mentions, users(&[1, 2]));
    assert_eq!(places(&after), [(0, 7, 1), (8, 3, 2)]);
    let spans = after.spans.iter().map(|span| MentionSpan {
        start: span.start,
        length: span.length,
        user_id: span.user_id,
        nickname: nick("xy"),
    });
    assert!(MentionSpans::new(spans.collect()).is_ok());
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
        Resolution::none()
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
        Resolution::none()
    );
}

/// F281: one span per occurrence, mention or not, in the order of the text.
#[test]
fn every_occurrence_has_its_span() {
    let names = names();
    let known = directory(&names);
    let resolution = resolve("@bob et @BOB, puis @alice", user(9), false, &known);
    assert_eq!(resolution.mentions, users(&[1, 2]));
    assert_eq!(places(&resolution), [(0, 4, 2), (8, 4, 2), (19, 6, 1)]);
}

/// The author and a member who cannot read get a span, without being
/// mentioned (F116, F281).
#[test]
fn self_and_unreadable_users_get_a_span_without_a_mention() {
    let names = names();
    let known = directory(&names);
    let own = resolve("@alice c'est moi", user(1), false, &known);
    assert_eq!(own.mentions, users(&[]));
    assert_eq!(places(&own), [(0, 6, 1)]);
    let hidden = resolve("salut @carol", user(9), false, &known);
    assert_eq!(hidden.mentions, users(&[]));
    assert_eq!(places(&hidden), [(6, 6, 6)]);
}

/// Next to an `@tous` from an admin, the `@nickname` keep their span; `@tous`
/// has none, nor the user named "tous" when `@tous` wins.
#[test]
fn spans_survive_next_to_everyone() {
    let names = names();
    let known = directory(&names);
    let resolution = resolve("@tous et @bob", user(9), true, &known);
    assert_eq!(resolution.mentions, MentionSet::Everyone);
    assert_eq!(places(&resolution), [(9, 4, 2)]);
    let member = resolve("@tous et @bob", user(9), false, &known);
    assert_eq!(places(&member), [(9, 4, 2)]);
}

/// F198: no span in code.
#[test]
fn no_span_in_code() {
    let names = names();
    let known = directory(&names);
    let resolution = resolve("`@alice` et\n```\n@bob\n```", user(9), false, &known);
    assert_eq!(resolution, Resolution::none());
    let mixed = resolve("`@alice` @bob", user(9), false, &known);
    assert_eq!(places(&mixed), [(9, 4, 2)]);
}

/// Positions count code points: an emoji of four bytes (and two UTF-16
/// units) is one character.
#[test]
fn positions_are_code_points_after_an_emoji() {
    let names = names();
    let known = directory(&names);
    let resolution = resolve("👋🏽 é @bob", user(9), false, &known);
    assert_eq!(places(&resolution), [(5, 4, 2)]);
}

/// A nickname with a space, and the longest nickname kept: the span covers
/// what was matched.
#[test]
fn span_covers_the_longest_nickname_with_its_space() {
    let names = names();
    let known = directory(&names);
    let long = resolve("@JEAN PAUL viens", user(9), false, &known);
    assert_eq!(places(&long), [(0, 10, 3)]);
    let short = resolve("@jean pierre", user(9), false, &known);
    assert_eq!(places(&short), [(0, 5, 4)]);
}

/// The 100th occurrence has its span, the 101st not, so that the spans of
/// a message never exceed `MAX_MENTION_SPANS` (bounded through
/// `MAX_MENTION_STARTS`); the mention stays.
#[test]
fn hundredth_occurrence_has_a_span_not_the_next() {
    let names = names();
    let known = directory(&names);
    let body = "@bob ".repeat(MAX_MENTION_SPANS + 1);
    let resolution = resolve(&body, user(9), false, &known);
    assert_eq!(resolution.mentions, users(&[2]));
    assert_eq!(resolution.spans.len(), MAX_MENTION_SPANS);
    let last = resolution.spans.last().unwrap();
    assert_eq!(last.start.get(), 5 * (MAX_MENTION_SPANS as u64 - 1));
}

/// A character whose lowercase has two characters: the span counts the
/// characters of the text, not of the folded nickname.
#[test]
fn span_length_counts_the_written_characters() {
    let name = [nick("İris")];
    let known = [Mentionable {
        user_id: user(1),
        nickname: &name[0],
        can_read: true,
    }];
    let resolution = resolve("@İRIS !", user(9), false, &known);
    assert_eq!(places(&resolution), [(0, 5, 1)]);
}
