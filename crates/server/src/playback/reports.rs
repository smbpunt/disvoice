//! What the players of the viewers say of a video, pure logic: how long it
//! is, where it starts, when it is over (F534) and when it is given up
//! (F536). The server alone decides of the end; since nobody else knows the
//! length of a video, it believes the viewers on that. At worst an entry ends
//! too early or too late.

use std::collections::HashMap;
use std::time::Duration;

use disvoice_protocol::{PlaybackDuration, PlaybackOutcome, PlaybackPosition, UserId};

/// How far from where the entry waits its first player can say it starts: it
/// has played a second when it says so, a little more on a slow link. Beyond,
/// it would be a way to move everyone without controlling the entry (F522).
const START_GAP: Duration = Duration::from_secs(10);

/// Length of an entry: the one known from its launch, or what its viewers
/// say, the last word of each.
#[derive(Debug, Default)]
pub(super) struct Lengths {
    known: Option<PlaybackDuration>,
    told: HashMap<UserId, PlaybackDuration>,
}

impl Lengths {
    /// Length of an entry whose launch gave `known`.
    pub(super) fn new(known: Option<PlaybackDuration>) -> Self {
        Self {
            known,
            told: HashMap::new(),
        }
    }

    /// The player of `user` says this length, in place of what it said
    /// before: that of an advertisement is thus corrected.
    pub(super) fn tell(&mut self, user: UserId, length: PlaybackDuration) {
        self.told.insert(user, length);
    }

    /// The known one, or the median of what the viewers say: the longest of
    /// two, the upper one in the middle of an even number.
    pub(super) fn agreed(&self) -> Option<PlaybackDuration> {
        self.known.or_else(|| {
            let mut told: Vec<PlaybackDuration> = self.told.values().copied().collect();
            told.sort_unstable();
            told.get(told.len() / 2).copied()
        })
    }
}

/// Why the player of a viewer does not play the video (F536).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Finding {
    /// YouTube refuses to play it there.
    Blocked,
    /// It is a live stream.
    Live,
}

impl From<Finding> for PlaybackOutcome {
    fn from(finding: Finding) -> Self {
        match finding {
            Finding::Blocked => PlaybackOutcome::Blocked,
            Finding::Live => PlaybackOutcome::Live,
        }
    }
}

/// How much a finding weighs (F536).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Word {
    /// That of the requester or of an admin: enough alone.
    Decides,
    /// That of someone else: with all those who watch.
    Counts,
}

/// Is the entry given up, and why (F536)? `players` holds what the player of
/// each viewer found, `None` for one that found nothing against the video, or
/// that played it before it was hidden. A
/// word that decides is enough; otherwise all of them must agree, so that a
/// refusal in one country does not cut the others. Without a viewer, nothing
/// is given up. When they differ, only a unanimous live stream is one.
pub(super) fn given_up(
    players: impl IntoIterator<Item = Option<(Finding, Word)>>,
) -> Option<Finding> {
    let mut all = None;
    let mut unanimous = true;
    for player in players {
        match player {
            Some((finding, Word::Decides)) => return Some(finding),
            Some((finding, Word::Counts)) => {
                all = match all {
                    None | Some(Finding::Live) => Some(finding),
                    Some(Finding::Blocked) => Some(Finding::Blocked),
                }
            }
            None => unanimous = false,
        }
    }
    all.filter(|_| unanimous)
}

/// Where an entry that waits at `held` starts, its first player being at
/// `told`: there, unless it is too far.
pub(super) fn start(held: Duration, told: PlaybackPosition) -> Duration {
    let told = Duration::from_millis(told.get());
    if told.abs_diff(held) <= START_GAP {
        told
    } else {
        held
    }
}

/// Is an entry of this length over at this position? Never while its length is
/// unknown.
pub(super) fn is_over(position: Duration, length: Option<PlaybackDuration>) -> bool {
    length.is_some_and(|length| position >= Duration::from_millis(length.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(seconds: u64) -> PlaybackDuration {
        PlaybackDuration::new(seconds * 1000).unwrap()
    }

    fn agreed(told: &[(u64, u64)]) -> Option<u64> {
        let mut lengths = Lengths::default();
        for (user, seconds) in told {
            lengths.tell(UserId::new(*user).unwrap(), length(*seconds));
        }
        lengths.agreed().map(|agreed| agreed.get() / 1000)
    }

    /// F534: alone, one is believed; the longest of two; then the median, that
    /// one liar cannot move beyond what the others say.
    #[test]
    fn the_length_is_the_median_of_what_the_viewers_say() {
        assert_eq!(agreed(&[]), None);
        assert_eq!(agreed(&[(1, 15)]), Some(15));
        assert_eq!(agreed(&[(1, 15), (2, 200)]), Some(200));
        assert_eq!(agreed(&[(1, 200), (2, 1), (3, 201)]), Some(200));
        assert_eq!(agreed(&[(1, 200), (2, 9_000), (3, 201)]), Some(201));
        assert_eq!(agreed(&[(1, 1), (2, 200), (3, 201), (4, 202)]), Some(201));
    }

    /// F534: that of an advertisement is corrected by the same player; nobody
    /// weighs twice.
    #[test]
    fn each_viewer_has_one_say() {
        assert_eq!(agreed(&[(1, 15), (1, 212)]), Some(212));
        let liar = [(1, 1), (1, 1), (1, 1), (2, 200), (3, 201)];
        assert_eq!(agreed(&liar), Some(200));
    }

    /// The length known from the launch is not discussed.
    #[test]
    fn a_known_length_wins() {
        let mut lengths = Lengths::new(Some(length(300)));
        lengths.tell(UserId::new(1).unwrap(), length(2));
        assert_eq!(lengths.agreed(), Some(length(300)));
    }

    /// F522, F534: the first player tells where it starts, but does not move
    /// the entry elsewhere.
    #[test]
    fn the_first_player_starts_close_to_where_the_entry_waits() {
        let s = Duration::from_secs;
        let at = |held, told: u64| start(s(held), PlaybackPosition::new(told * 1000).unwrap());
        assert_eq!(at(0, 2), s(2));
        assert_eq!(at(300, 298), s(298));
        assert_eq!(at(300, 310), s(310));
        for far in [0, 289, 311, 40_000] {
            assert_eq!(at(300, far), s(300));
        }
    }

    /// F536: the requester or an admin alone, or all those who watch; one of
    /// two or of three passes nothing, and nobody neither.
    #[test]
    fn a_video_is_given_up_by_one_who_decides_or_by_all() {
        use Finding::{Blocked, Live};
        let counts = |finding| Some((finding, Word::Counts));
        let decides = |finding| Some((finding, Word::Decides));
        for (players, expected) in [
            (vec![], None),
            (vec![None], None),
            (vec![counts(Blocked)], Some(Blocked)),
            (vec![counts(Blocked), None], None),
            (vec![None, None, counts(Live)], None),
            (vec![counts(Blocked), counts(Blocked), None], None),
            (vec![counts(Blocked), counts(Blocked)], Some(Blocked)),
            (vec![counts(Live), counts(Live)], Some(Live)),
            (vec![counts(Live), counts(Blocked)], Some(Blocked)),
            (vec![counts(Blocked), counts(Live)], Some(Blocked)),
            (vec![None, decides(Live), counts(Blocked)], Some(Live)),
            (vec![None, None, decides(Blocked)], Some(Blocked)),
        ] {
            assert_eq!(given_up(players.clone()), expected, "{players:?}");
        }
    }

    #[test]
    fn an_entry_is_over_at_its_length_and_never_without_one() {
        let s = Duration::from_secs;
        assert!(!is_over(s(199), Some(length(200))));
        assert!(is_over(s(200), Some(length(200))));
        assert!(!is_over(s(40_000), None));
    }
}
