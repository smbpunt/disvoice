//! Appariement des signes de mise en forme d'une ligne (F190).
//!
//! Une pile des suites qui peuvent ouvrir. Une suite qui peut fermer cherche,
//! du haut de la pile, la dernière ouverture qui lui va : même signe, et pour
//! `*`, même forme (`*` avec `*`, `**` avec `**`). Les ouvertures posées
//! au-dessus restent du texte ordinaire, ce qui garantit des paires bien
//! emboîtées. Les signes se consomment par l'intérieur : `***a***` donne du
//! gras dans de l'italique.

use super::tokens::{Mark, Run, Sign, Token};

impl Sign {
    /// Nombre minimal de caractères pour former un signe.
    fn unit(self) -> usize {
        match self {
            Self::Star => 1,
            Self::Tilde | Self::Pipe => 2,
        }
    }

    /// Mise en forme posée en appariant deux suites ayant encore `closer` et
    /// `opener` caractères disponibles, s'il y en a une.
    ///
    /// Pour `*` : gras si les deux ont au moins deux caractères ; italique si
    /// les deux en ont un nombre impair (`*` avec `*` ou avec le reste d'un
    /// `***`). Un `*` seul ne ferme donc jamais un `**`, ni l'inverse.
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

/// Apparie les suites de signes des jetons, en remplissant leurs `closes` et
/// `opens`. Chaque suite est examinée une fois : le travail est borné.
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

/// Ferme autant de paires que possible avec la suite `i` (de signe `sign`),
/// qui a `left` caractères. Rend le nombre de caractères restants.
fn close_with(
    tokens: &mut [Token<'_>],
    stack: &mut Vec<usize>,
    i: usize,
    sign: Sign,
    mut left: usize,
) -> usize {
    // Deux suites du même signe ne sont jamais voisines (elles n'en feraient
    // qu'une) : une paire entoure toujours quelque chose.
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

/// Ouverture la plus haute de la pile qui va avec une fermeture de signe
/// `sign` ayant `left` caractères : sa profondeur et la mise en forme posée.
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
