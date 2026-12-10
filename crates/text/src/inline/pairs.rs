//! Pairing of the formatting markers of a line (F190).
//!
//! A stack of the runs that can open. A run that can close looks,
//! from the top of the stack, for the last opening that fits it: same marker, and for
//! `*`, same shape (`*` with `*`, `**` with `**`). Openings placed
//! above it stay ordinary text, which guarantees well-nested
//! pairs. Markers are consumed from the inside: `***a***` gives
//! bold inside italic.

use super::tokens::{Mark, Run, Sign, Token};

impl Sign {
    /// Minimum number of characters to form a marker.
    fn unit(self) -> usize {
        match self {
            Self::Star => 1,
            Self::Tilde | Self::Pipe => 2,
        }
    }

    /// Formatting applied by pairing two runs that still have `closer` and
    /// `opener` characters available, if there is one.
    ///
    /// For `*`: bold if both have at least two characters; italic if
    /// both have an odd number (`*` with `*` or with the remainder of a
    /// `***`). A lone `*` therefore never closes a `**`, nor the reverse.
    fn mark(self, closer: usize, opener: usize) -> Option<Mark> {
        match self {
            Self::Star if closer >= 2 && opener >= 2 => Some(Mark::Bold),
            Self::Star if closer % 2 == 1 && opener % 2 == 1 => Some(Mark::Italic),
            Self::Star => None,
            Self::Tilde => Some(Mark::Strike),
            Self::Pipe => Some(Mark::Spoiler),
        }
    }
}

/// Pairs the runs of markers of the tokens, filling their `closes` and
/// `opens`. Each run is examined once: the work is bounded.
pub(super) fn pair_runs(tokens: &mut [Token<'_>]) {
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..tokens.len() {
        let Some(run) = run_at(tokens, i) else {
            continue;
        };
        let (sign, len, can_open, can_close) = (run.sign, run.len, run.can_open, run.can_close);
        let left = if can_close {
            close_with(tokens, &mut stack, i, sign, len)
        } else {
            len
        };
        if can_open
            && left >= sign.unit()
            && let Some(run) = run_at_mut(tokens, i)
        {
            run.open_left = left;
            stack.push(i);
        }
    }
}

/// Closes as many pairs as possible with run `i` (of marker `sign`),
/// which has `left` characters. Returns the number of remaining characters.
fn close_with(
    tokens: &mut [Token<'_>],
    stack: &mut Vec<usize>,
    i: usize,
    sign: Sign,
    mut left: usize,
) -> usize {
    // Two runs of the same marker are never neighbours (they would make
    // only one): a pair always surrounds something.
    while let Some((depth, mark)) = find_opener(tokens, stack, sign, left) {
        stack.truncate(depth + 1);
        let Some(opener) = stack.last().and_then(|&j| run_at_mut(tokens, j)) else {
            break;
        };
        opener.opens.push(mark);
        opener.open_left = opener.open_left.saturating_sub(mark.width());
        if opener.open_left < sign.unit() {
            stack.pop();
        }
        if let Some(closer) = run_at_mut(tokens, i) {
            closer.closes.push(mark);
        }
        left = left.saturating_sub(mark.width());
    }
    left
}

/// Highest opening of the stack that goes with a closing of marker
/// `sign` having `left` characters: its depth and the formatting applied.
fn find_opener(
    tokens: &[Token<'_>],
    stack: &[usize],
    sign: Sign,
    left: usize,
) -> Option<(usize, Mark)> {
    if left < sign.unit() {
        return None;
    }
    stack.iter().enumerate().rev().find_map(|(depth, &j)| {
        let opener = run_at(tokens, j).filter(|run| run.sign == sign)?;
        sign.mark(left, opener.open_left).map(|mark| (depth, mark))
    })
}

fn run_at<'t>(tokens: &'t [Token<'_>], i: usize) -> Option<&'t Run> {
    match tokens.get(i)? {
        Token::Run(run) => Some(run),
        Token::Text(_) | Token::Code(_) | Token::Link(_) => None,
    }
}

fn run_at_mut<'t>(tokens: &'t mut [Token<'_>], i: usize) -> Option<&'t mut Run> {
    match tokens.get_mut(i)? {
        Token::Run(run) => Some(run),
        Token::Text(_) | Token::Code(_) | Token::Link(_) => None,
    }
}
