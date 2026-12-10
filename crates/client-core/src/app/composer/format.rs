//! Effet d'un bouton de la barre d'outils sur le brouillon (F195, F196) :
//! fonction pure de (brouillon, sélection, bouton) vers (brouillon,
//! sélection). Les signes sont ceux de F190 et F191 ; ce qui est déjà mis
//! en forme est lu par `disvoice_text::parse` ([`read`]), sans règle
//! réécrite ici.
//!
//! Règles (docs/v1.5/decisions.md, « Boutons (F195) ») :
//!
//! - avec une sélection, « Gras », « Italique », « Barré », « Spoiler » et
//!   « Code » entourent chaque ligne touchée de leurs signes, blancs du bord
//!   et signe de citation ou de liste laissés dehors ; « Code » sur
//!   plusieurs lignes donne un bloc ; « Citation » et « Liste » posent leur
//!   signe au début de chaque ligne ;
//! - une ligne que l'analyseur lit déjà entièrement mise en forme en sort
//!   (signes juste dedans ou juste autour enlevés) quand toutes le sont ;
//!   sinon les autres lignes en reçoivent, et un ajout n'est gardé que si
//!   l'analyseur lit ensuite la ligne mise en forme sans signe visible :
//!   sinon la ligne est laissée (limites connues dans les tests, par
//!   exemple un accent grave seul dans une sélection passée en code) ;
//! - sans sélection, un bouton insère ses signes et place le curseur
//!   dedans ; un second clic enlève la paire vide autour du curseur ;
//! - un bouton qui ferait dépasser 2 000 caractères ne fait rien.

use std::ops::Range;

use disvoice_protocol::MAX_MESSAGE_CHARS;

use pair::pair_edits;
use prefix::prefix_edits;

/// Bouton de la barre d'outils (F195) ; « Gras » et « Italique » ont aussi
/// leur raccourci (F196).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatButton {
    /// Gras (`**`).
    Bold,
    /// Italique (`*`).
    Italic,
    /// Barré (`~~`).
    Strike,
    /// Code en ligne (`` ` ``), ou bloc (` ``` `) sur plusieurs lignes.
    Code,
    /// Citation (`> ` en début de ligne).
    Quote,
    /// Liste à puces (`- ` en début de ligne).
    List,
    /// Spoiler (`||`).
    Spoiler,
}

impl FormatButton {
    /// Les boutons, dans l'ordre de la barre.
    pub const ALL: [FormatButton; 7] = [
        FormatButton::Bold,
        FormatButton::Italic,
        FormatButton::Strike,
        FormatButton::Code,
        FormatButton::Quote,
        FormatButton::List,
        FormatButton::Spoiler,
    ];
}

/// Brouillon et sélection après un bouton ; la sélection va de `start`
/// (ancre) à `end` (curseur), vide pour un simple curseur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Formatted {
    pub(crate) text: String,
    pub(crate) selection: Range<usize>,
}

/// Applique `button` au brouillon `text` dont `selection` (octets) est
/// sélectionnée. `None` : sélection hors du texte ou hors d'un caractère,
/// ou résultat qui dépasserait 2 000 caractères (F195).
pub(crate) fn apply(
    text: &str,
    selection: Range<usize>,
    button: FormatButton,
) -> Option<Formatted> {
    let valid = selection.start <= selection.end
        && selection.end <= text.len()
        && text.is_char_boundary(selection.start)
        && text.is_char_boundary(selection.end);
    if !valid {
        return None;
    }
    let (edits, selection) = match sign(button) {
        Sign::Pair(pair) => pair_edits(text, selection, pair, button),
        Sign::Prefix(prefix) => prefix_edits(text, selection, prefix),
    };
    let formatted = edits.apply(text);
    let (before, after) = (text.chars().count(), formatted.chars().count());
    if after > MAX_MESSAGE_CHARS && after > before {
        return None;
    }
    Some(Formatted {
        text: formatted,
        selection,
    })
}

/// Signes d'un bouton.
enum Sign {
    /// Paire autour du texte : un caractère répété.
    Pair(Pair),
    /// Signe en début de ligne.
    Prefix(&'static str),
}

#[derive(Clone, Copy)]
struct Pair {
    ch: char,
    count: usize,
    run: Run,
}

/// Quand une suite de signes collés porte la mise en forme d'une paire.
#[derive(Clone, Copy)]
enum Run {
    /// Au moins `count` signes.
    AtLeast,
    /// Un nombre impair : gras et italique partagent l'astérisque, `***`
    /// est les deux et `**` le gras seul (F190).
    Odd,
    /// Un seul : le code en ligne tient entre deux accents graves simples.
    One,
}

impl Pair {
    fn text(self) -> String {
        self.ch.to_string().repeat(self.count)
    }

    /// Une suite de `run` signes collés porte-t-elle cette mise en forme ?
    fn present(self, run: usize) -> bool {
        match self.run {
            Run::AtLeast => run >= self.count,
            Run::Odd => run % 2 == 1,
            Run::One => run == 1,
        }
    }
}

fn sign(button: FormatButton) -> Sign {
    let pair = |ch, count, run| Sign::Pair(Pair { ch, count, run });
    match button {
        FormatButton::Bold => pair('*', 2, Run::AtLeast),
        FormatButton::Italic => pair('*', 1, Run::Odd),
        FormatButton::Strike => pair('~', 2, Run::AtLeast),
        FormatButton::Code => pair('`', 1, Run::One),
        FormatButton::Spoiler => pair('|', 2, Run::AtLeast),
        FormatButton::Quote => Sign::Prefix("> "),
        FormatButton::List => Sign::Prefix("- "),
    }
}

/// Morceau de chaque ligne touchée par la sélection, blancs du bord
/// retirés ; les morceaux faits de blancs seulement sont laissés.
fn segments(text: &str, selection: &Range<usize>) -> Vec<Range<usize>> {
    if selection.is_empty() {
        return Vec::new();
    }
    lines(text)
        .filter_map(|line| {
            let start = line.start.max(selection.start);
            let end = line.end.min(selection.end);
            (start < end).then(|| trimmed(text, start..end))
        })
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// `range` sans les blancs de ses bords.
fn trimmed(text: &str, range: Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let start = range.start + (part.len() - part.trim_start().len());
    let end = range.end - (part.len() - part.trim_end().len());
    start..end.max(start)
}

/// Plages des lignes du texte, sans leur saut de ligne.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    text.split('\n').map(move |line| {
        let range = start..start + line.len();
        start = range.end + 1;
        range
    })
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |index| index + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |index| at + index)
}

/// Remplacements dans le texte, dans l'ordre du texte, sans chevauchement.
#[derive(Default)]
struct Edits(Vec<(Range<usize>, String)>);

impl Edits {
    fn push(&mut self, range: Range<usize>, insert: &str) {
        self.0.push((range, insert.to_owned()));
    }

    fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 16);
        let mut at = 0;
        for (range, insert) in &self.0 {
            out.push_str(&text[at..range.start]);
            out.push_str(insert);
            at = range.end;
        }
        out.push_str(&text[at..]);
        out
    }

    /// Place dans le texte modifié de la position `at` ; `lean` dit de
    /// quel côté d'un texte inséré juste à `at`, ou remplaçant une plage
    /// qui contient `at`, elle se retrouve.
    fn map(&self, at: usize, lean: Lean) -> usize {
        let after = lean == Lean::After;
        let (mut added, mut removed) = (0, 0);
        for (range, insert) in &self.0 {
            let counted = range.end < at || (range.end == at && (!range.is_empty() || after));
            if counted {
                added += insert.len();
                removed += range.len();
            } else if range.start < at {
                let inserted = if after { insert.len() } else { 0 };
                return range.start + added - removed + inserted;
            } else {
                break;
            }
        }
        at + added - removed
    }
}

/// Côté d'un texte inséré où se retrouve une position ([`Edits::map`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lean {
    /// Avant le texte inséré.
    Before,
    /// Après le texte inséré.
    After,
}

mod block;
mod pair;
mod prefix;
mod read;
#[cfg(test)]
mod tests;
