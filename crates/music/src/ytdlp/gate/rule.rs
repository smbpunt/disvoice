//! When YouTube can be asked something (F564). Pure: no file, no clock.
//!
//! A refusal of the address closes the gate for 10 minutes. One request then
//! goes alone: refused, the gate closes again, for 30 minutes; answered, it
//! opens for all.

use std::time::Duration;

use disvoice_protocol::MAX_YOUTUBE_WAIT_MS;
use tokio::time::Instant;

use crate::ytdlp::reason::Phrase;

/// Wait after a refusal, when YouTube answered before it.
const FIRST_WAIT: Duration = Duration::from_secs(10 * 60);

/// Wait after another refusal, YouTube not having answered in between. Also
/// the longest one read from the disk.
pub(super) const LONGEST_WAIT: Duration = Duration::from_millis(MAX_YOUTUBE_WAIT_MS);

/// A refusal this soon after the end of a wait means that YouTube goes on
/// refusing, even if it answered in between: it often answers the searches and
/// refuses the pieces.
const RECENT: Duration = Duration::from_secs(30 * 60);

/// What a request says of the address of this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ytdlp) enum Heard {
    /// YouTube answered, even that a video is private.
    Answer,
    /// YouTube refuses the address, in these words.
    Refusal(Phrase),
    /// Neither: abandoned, too long, network lost...
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    Closed {
        /// Nothing is asked before.
        until: Instant,
        /// Is the request that goes alone on its way?
        trying: bool,
    },
}

/// Leave to ask YouTube something, once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Leave {
    period: u64,
    /// Does it go alone?
    alone: bool,
}

/// Answer to a request that wants to leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    Granted(Leave),
    /// Not now: YouTube refuses the address.
    Refused,
    /// Another one is finding out.
    Wait,
}

/// A wait that starts, for the log of the admin (F565).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NewWait {
    pub(super) wait: Duration,
    /// What YouTube said.
    pub(super) phrase: Phrase,
    /// Does YouTube go on refusing? Then the network is worth a change.
    pub(super) again: bool,
}

/// The rule, and where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rule {
    state: State,
    /// Number of refusals so far. What a request says only counts in the
    /// period in which it left: five of them refused at the same time are one
    /// refusal, and a late answer does not open the gate.
    period: u64,
    /// End of the last wait, in progress or not, if it is known: one that was
    /// over before the start is not.
    last_wait: Option<Instant>,
}

impl Rule {
    /// `refused_until`: refusal known from the previous start, no answer
    /// having followed it.
    pub(super) fn new(refused_until: Option<Instant>, now: Instant) -> Self {
        let closed = |until| State::Closed {
            until,
            trying: false,
        };
        Self {
            state: refused_until.map_or(State::Open, closed),
            period: 0,
            last_wait: refused_until.filter(|until| *until > now),
        }
    }

    /// End of the last refusal, as long as no answer has followed it, even if
    /// it is over.
    pub(super) fn refusal(&self) -> Option<Instant> {
        match self.state {
            State::Open => None,
            State::Closed { until, .. } => Some(until),
        }
    }

    /// End of the wait in progress; `None`: there is none.
    pub(super) fn wait(&self, now: Instant) -> Option<Instant> {
        self.refusal().filter(|until| *until > now)
    }

    /// Can a request leave?
    pub(super) fn ask(&mut self, now: Instant) -> Admission {
        let alone = match &mut self.state {
            State::Open => false,
            State::Closed { until, .. } if *until > now => return Admission::Refused,
            State::Closed { trying: true, .. } => return Admission::Wait,
            State::Closed { trying, .. } => {
                *trying = true;
                true
            }
        };
        Admission::Granted(Leave {
            period: self.period,
            alone,
        })
    }

    /// Takes the end of a request into account. The wait it starts, if any.
    pub(super) fn ended(&mut self, leave: Leave, heard: Heard, now: Instant) -> Option<NewWait> {
        if leave.period != self.period {
            return None;
        }
        match heard {
            Heard::Answer => self.state = State::Open,
            Heard::Refusal(phrase) => return Some(self.refused(phrase, now)),
            Heard::Nothing => {
                if let (true, State::Closed { trying, .. }) = (leave.alone, &mut self.state) {
                    *trying = false;
                }
            }
        }
        None
    }

    fn refused(&mut self, phrase: Phrase, now: Instant) -> NewWait {
        let (wait, again) = match self.state {
            State::Open => {
                let recent = |end| now.saturating_duration_since(end) < RECENT;
                (FIRST_WAIT, self.last_wait.is_some_and(recent))
            }
            State::Closed { .. } => (LONGEST_WAIT, true),
        };
        let until = now + wait;
        self.period += 1;
        self.last_wait = Some(until);
        self.state = State::Closed {
            until,
            trying: false,
        };
        NewWait {
            wait,
            phrase,
            again,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);
    const SECOND: Duration = Duration::from_secs(1);

    const REFUSAL: Heard = Heard::Refusal(Phrase::NOT_A_BOT);

    fn new_rule() -> Rule {
        Rule::new(None, Instant::now())
    }

    fn granted(rule: &mut Rule, now: Instant) -> Leave {
        match rule.ask(now) {
            Admission::Granted(leave) => leave,
            other => panic!("granted expected: {other:?}"),
        }
    }

    /// One request, answered so.
    fn hear(rule: &mut Rule, heard: Heard, now: Instant) -> Option<NewWait> {
        let leave = granted(rule, now);
        rule.ended(leave, heard, now)
    }

    /// Does this refusal say that YouTube goes on refusing?
    fn again(rule: &mut Rule, now: Instant) -> bool {
        hear(rule, REFUSAL, now).unwrap().again
    }

    /// F564: 10 minutes, then 30 at each new refusal; an answer goes back to
    /// 10.
    #[test]
    fn the_waits_follow_each_other() {
        let (mut rule, mut now) = (new_rule(), Instant::now());
        let waits = |rule: &mut Rule, now: &mut Instant, minutes: u32| {
            hear(rule, REFUSAL, *now);
            assert_eq!(rule.wait(*now), Some(*now + minutes * MINUTE));
            *now += minutes * MINUTE;
            assert_eq!(rule.ask(*now - SECOND), Admission::Refused);
            assert_eq!(rule.wait(*now), None);
        };
        for minutes in [10, 30, 30] {
            waits(&mut rule, &mut now, minutes);
        }
        // Says nothing: the next one still counts as another refusal.
        hear(&mut rule, Heard::Nothing, now);
        waits(&mut rule, &mut now, 30);
        hear(&mut rule, Heard::Answer, now);
        assert_eq!(rule.refusal(), None);
        waits(&mut rule, &mut now, 10);
    }

    /// F564: five refusals at the same time are one, 10 minutes long.
    #[test]
    fn simultaneous_refusals_count_once() {
        let (mut rule, now) = (new_rule(), Instant::now());
        let leaves: Vec<_> = (0..5).map(|_| granted(&mut rule, now)).collect();
        let mut waits = Vec::new();
        for (late, leave) in (0..).zip(leaves) {
            waits.extend(rule.ended(leave, REFUSAL, now + late * SECOND));
        }
        let first = NewWait {
            wait: 10 * MINUTE,
            phrase: Phrase::NOT_A_BOT,
            again: false,
        };
        assert_eq!(waits, [first]);
        assert_eq!(rule.wait(now), Some(now + 10 * MINUTE));
    }

    /// F564: what left before a refusal neither opens the gate, nor closes it
    /// again, even once the wait is over.
    #[test]
    fn late_answers_are_ignored() {
        let (mut rule, now) = (new_rule(), Instant::now());
        let late = [(); 4].map(|()| granted(&mut rule, now));
        hear(&mut rule, REFUSAL, now);
        rule.ended(late[0], Heard::Answer, now);
        assert_eq!(rule.ask(now), Admission::Refused);
        let after = now + 10 * MINUTE;
        let alone = granted(&mut rule, after);
        rule.ended(late[1], Heard::Answer, after);
        rule.ended(late[2], Heard::Nothing, after);
        assert_eq!(rule.ask(after), Admission::Wait);
        rule.ended(alone, Heard::Answer, after);
        rule.ended(late[3], REFUSAL, after);
        granted(&mut rule, after);
    }

    /// F564: once the wait is over, one request goes first, and the others
    /// wait for what it says.
    #[test]
    fn one_request_goes_first() {
        let (mut rule, now) = (new_rule(), Instant::now());
        hear(&mut rule, REFUSAL, now);
        let after = now + 10 * MINUTE;
        let first = granted(&mut rule, after);
        assert_eq!(rule.ask(after), Admission::Wait);
        // Abandoned, it leaves its turn, to one only.
        rule.ended(first, Heard::Nothing, after);
        let second = granted(&mut rule, after);
        assert_eq!(rule.ask(after), Admission::Wait);
        rule.ended(second, Heard::Answer, after);
        granted(&mut rule, after);
        granted(&mut rule, after);
    }

    /// F565: not at the first refusal, but at each one that follows without an
    /// answer in between.
    #[test]
    fn youtube_goes_on_refusing_from_the_second_refusal() {
        let (mut rule, now) = (new_rule(), Instant::now());
        assert!(!again(&mut rule, now));
        hear(&mut rule, Heard::Nothing, now + 10 * MINUTE);
        // However late.
        assert!(again(&mut rule, now + 600 * MINUTE));
        assert!(again(&mut rule, now + 630 * MINUTE));
    }

    /// F565: YouTube answers a search, then refuses: it goes on if the wait
    /// ended less than 30 minutes before. The waits stay those of F564.
    #[test]
    fn a_refusal_soon_after_a_wait_goes_on() {
        for (after, expected) in [
            (Duration::ZERO, true),
            (29 * MINUTE, true),
            (30 * MINUTE - SECOND, true),
            (30 * MINUTE, false),
            (31 * MINUTE, false),
        ] {
            let (mut rule, now) = (new_rule(), Instant::now());
            hear(&mut rule, REFUSAL, now);
            let end = now + 10 * MINUTE;
            hear(&mut rule, Heard::Answer, end);
            let new = hear(&mut rule, REFUSAL, end + after).unwrap();
            assert_eq!((new.again, new.wait), (expected, 10 * MINUTE), "{after:?}");
        }
    }

    /// F565: the end of a wait in progress at the start is known; that of one
    /// already over is not, and only counts until YouTube answers.
    #[test]
    fn a_wait_known_from_the_previous_start_counts() {
        let now = Instant::now();
        let over = || Rule::new(Some(now), now);
        assert!(again(&mut over(), now));
        for (mut rule, expected) in [
            (over(), false),
            (Rule::new(Some(now + 4 * MINUTE), now), true),
        ] {
            let after = now + 4 * MINUTE;
            hear(&mut rule, Heard::Answer, after);
            assert_eq!(again(&mut rule, after + MINUTE), expected);
        }
    }
}
