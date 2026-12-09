//! Lignes visuelles d'un champ à plusieurs lignes (F197) : les lignes
//! écrites, repliées à la largeur du champ, lues dans les `wrap_boundaries`
//! de GPUI (piste retenue par T56). Elles servent au dessin du curseur et
//! de la sélection, aux clics, aux flèches haut et bas et aux méthodes de
//! saisie du système.
//!
//! Deux défauts de GPUI 0.2.2 sont évités ici : `closest_index_for_x` rend
//! la fin de la ligne pour tout point de son dernier glyphe (on compare au
//! milieu de chaque caractère, fin de ligne comprise), et
//! `position_for_index` place une position de repli à la fin de la ligne
//! précédente (elle appartient ici à la ligne qu'elle commence).

use std::ops::Range;

use gpui::{Pixels, Point, WrapBoundary, WrappedLine, point};

/// Sens d'une flèche verticale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    Up,
    Down,
}

/// Une ligne visuelle.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    /// Octets du texte qu'elle couvre, sans le saut de ligne.
    pub(super) range: Range<usize>,
    /// Bord gauche de chaque caractère dessiné (octet, abscisse depuis le
    /// début de la ligne visuelle), puis la fin de la ligne.
    pub(super) stops: Vec<(usize, Pixels)>,
    /// Dernière ligne visuelle de sa ligne écrite : la position de sa fin
    /// lui appartient (sinon c'est le début de la ligne suivante).
    pub(super) last: bool,
}

impl Row {
    /// Abscisse d'une position de la ligne.
    fn x(&self, index: usize) -> Pixels {
        self.stops
            .iter()
            .find(|(stop, _)| *stop >= index)
            .or(self.stops.last())
            .map_or(Pixels::ZERO, |(_, x)| *x)
    }

    /// Fin de la ligne dessinée.
    pub(super) fn end_x(&self) -> Pixels {
        self.stops.last().map_or(Pixels::ZERO, |(_, x)| *x)
    }

    /// Position la plus proche de l'abscisse `x`, au milieu des
    /// caractères. Une ligne repliée ne rend pas sa fin, qui est le début
    /// de la suivante : on reste sur la ligne visée.
    fn index_at(&self, x: Pixels) -> usize {
        let usable = if self.last {
            self.stops.len()
        } else {
            self.stops.len().saturating_sub(1)
        };
        self.stops[..usable]
            .iter()
            .min_by(|(_, a), (_, b)| distance(*a, x).total_cmp(&distance(*b, x)))
            .map_or(self.range.start, |(index, _)| *index)
    }
}

/// Lignes visuelles d'un texte mis en forme.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Rows {
    rows: Vec<Row>,
    line_height: Pixels,
}

impl Rows {
    /// Lignes visuelles des lignes écrites mises en forme par
    /// `shape_text` (une `WrappedLine` par ligne écrite, séparées par un
    /// `\n` dans le texte).
    pub(super) fn from_lines(lines: &[WrappedLine], line_height: Pixels) -> Self {
        Self::from_shaped(lines.iter().map(Shaped::of), line_height)
    }

    fn from_shaped(lines: impl IntoIterator<Item = Shaped>, line_height: Pixels) -> Self {
        let mut rows = Vec::new();
        let mut base = 0;
        for line in lines {
            let (mut from, mut start, mut start_x) = (0, 0, Pixels::ZERO);
            for &flat in &line.breaks {
                let (index, x) = line.glyphs[flat];
                let glyphs = &line.glyphs[from..flat];
                rows.push(row(glyphs, base, start..index, start_x, x, false));
                (from, start, start_x) = (flat, index, x);
            }
            let glyphs = &line.glyphs[from..];
            rows.push(row(
                glyphs,
                base,
                start..line.len,
                start_x,
                line.width,
                true,
            ));
            base += line.len + 1;
        }
        Self { rows, line_height }
    }

    /// Aucune ligne : la mise en forme a échoué.
    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Nombre de lignes visuelles, une au moins.
    pub(super) fn count(&self) -> usize {
        self.rows.len().max(1)
    }

    pub(super) fn line_height(&self) -> Pixels {
        self.line_height
    }

    pub(super) fn row(&self, row: usize) -> Option<&Row> {
        self.rows.get(row)
    }

    /// Ligne visuelle d'une position.
    pub(super) fn row_of(&self, index: usize) -> usize {
        self.rows
            .iter()
            .position(|row| row.range.contains(&index) || (row.last && row.range.end == index))
            .unwrap_or(self.rows.len().saturating_sub(1))
    }

    /// Coin haut gauche du curseur placé à `index`.
    pub(super) fn position(&self, index: usize) -> Point<Pixels> {
        let at = self.row_of(index);
        let x = self.rows.get(at).map_or(Pixels::ZERO, |row| row.x(index));
        point(x, self.line_height * at as f32)
    }

    /// Position la plus proche d'un point (repère du texte).
    pub(super) fn index_at(&self, at: Point<Pixels>) -> usize {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return 0;
        };
        let row = (at.y / self.line_height).floor().max(0.) as usize;
        self.rows[row.min(last)].index_at(at.x)
    }

    /// Flèche haut ou bas depuis `index`, en visant l'abscisse `goal` :
    /// au-delà de la première ou de la dernière ligne, le début ou la fin
    /// du texte. `None` sans lignes.
    pub(super) fn vertical(
        &self,
        index: usize,
        goal: Pixels,
        direction: Direction,
    ) -> Option<usize> {
        let first = self.rows.first()?;
        let last = self.rows.last()?;
        let row = self.row_of(index);
        let target = match direction {
            Direction::Down => row + 1,
            Direction::Up if row == 0 => return Some(first.range.start),
            Direction::Up => row - 1,
        };
        match self.rows.get(target) {
            Some(target) => Some(target.index_at(goal)),
            None => Some(last.range.end),
        }
    }
}

/// Ligne écrite mise en forme, réduite à ce que les lignes visuelles en
/// lisent : glyphes (octet dans la ligne, abscisse), replis (rang du
/// glyphe qui commence la ligne visuelle suivante, dans la suite de tous
/// les glyphes), longueur en octets et largeur.
struct Shaped {
    glyphs: Vec<(usize, Pixels)>,
    breaks: Vec<usize>,
    len: usize,
    width: Pixels,
}

impl Shaped {
    fn of(line: &WrappedLine) -> Self {
        let layout = &line.unwrapped_layout;
        let glyphs: Vec<(usize, Pixels)> = layout
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|g| (g.index, g.position.x)))
            .collect();
        let run_lengths: Vec<usize> = layout.runs.iter().map(|run| run.glyphs.len()).collect();
        Self {
            breaks: flat_breaks(&run_lengths, &line.wrap_boundaries),
            glyphs,
            len: layout.len,
            width: layout.width,
        }
    }
}

/// Rang, dans la suite de tous les glyphes, de chaque repli que GPUI
/// donne par (suite de glyphes, glyphe dans la suite), dans l'ordre ; un
/// repli hors des glyphes est ignoré.
fn flat_breaks(run_lengths: &[usize], boundaries: &[WrapBoundary]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(run_lengths.len());
    let mut count = 0;
    for len in run_lengths {
        starts.push(count);
        count += len;
    }
    let mut flat: Vec<usize> = boundaries
        .iter()
        .filter_map(|boundary| Some(starts.get(boundary.run_ix)? + boundary.glyph_ix))
        .filter(|flat| *flat < count)
        .collect();
    // Croissants et distincts : chaque ligne visuelle est une tranche des
    // glyphes qui suit la précédente.
    flat.sort_unstable();
    flat.dedup();
    flat
}

fn distance(a: Pixels, b: Pixels) -> f32 {
    (f32::from(a) - f32::from(b)).abs()
}

/// Ligne visuelle faite des glyphes `glyphs` d'une ligne écrite qui
/// commence à l'octet `base`.
fn row(
    glyphs: &[(usize, Pixels)],
    base: usize,
    range: Range<usize>,
    start_x: Pixels,
    end_x: Pixels,
    last: bool,
) -> Row {
    let stops = glyphs
        .iter()
        .map(|(index, x)| (base + index, *x - start_x))
        .chain([(base + range.end, end_x - start_x)])
        .collect();
    Row {
        range: base + range.start..base + range.end,
        stops,
        last,
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// Ligne écrite de `len` caractères d'un octet, 10 points chacun.
    fn shaped(len: usize, breaks: Vec<usize>) -> Shaped {
        Shaped {
            glyphs: (0..len)
                .map(|index| (index, px(10. * index as f32)))
                .collect(),
            breaks,
            len,
            width: px(10. * len as f32),
        }
    }

    /// « ab cd » replié avant « cd », puis « ef », puis une ligne vide.
    fn sample() -> Rows {
        let lines = [shaped(5, vec![3]), shaped(2, vec![]), shaped(0, vec![])];
        Rows::from_shaped(lines, px(20.))
    }

    /// Les replis de GPUI deviennent des lignes visuelles : positions du
    /// texte entier (saut de ligne compté), abscisses depuis le début de
    /// chaque ligne visuelle, dernière ligne visuelle de chaque ligne
    /// écrite marquée.
    #[test]
    fn wrap_boundaries_become_rows() {
        let stops = |from: usize, to: usize| -> Vec<(usize, Pixels)> {
            (from..=to)
                .map(|index| (index, px(10. * (index - from) as f32)))
                .collect()
        };
        let row = |range: Range<usize>, last| Row {
            stops: stops(range.start, range.end),
            range,
            last,
        };
        let expected = vec![
            row(0..3, false),
            row(3..5, true),
            row(6..8, true),
            row(9..9, true),
        ];
        assert_eq!(sample().rows, expected);
    }

    /// Repli donné par (suite de glyphes, glyphe) : rang dans la suite de
    /// tous les glyphes ; un repli hors des glyphes est ignoré.
    #[test]
    fn wrap_boundaries_are_counted_across_runs() {
        let at = |run_ix, glyph_ix| WrapBoundary { run_ix, glyph_ix };
        assert_eq!(
            flat_breaks(&[3, 2], &[at(0, 2), at(1, 0), at(1, 1)]),
            vec![2, 3, 4]
        );
        assert_eq!(
            flat_breaks(&[3, 2], &[at(2, 0), at(1, 2)]),
            Vec::<usize>::new()
        );
        assert_eq!(flat_breaks(&[], &[at(0, 0)]), Vec::<usize>::new());
        assert_eq!(
            flat_breaks(&[4], &[at(0, 3), at(0, 1), at(0, 3)]),
            vec![1, 3]
        );
    }

    /// Une position de repli appartient à la ligne qu'elle commence ; la
    /// fin d'une ligne écrite à cette ligne.
    #[test]
    fn a_wrap_position_belongs_to_the_next_row() {
        let rows = sample();
        assert_eq!(rows.row_of(2), 0);
        assert_eq!(rows.row_of(3), 1);
        assert_eq!(rows.row_of(5), 1);
        assert_eq!(rows.row_of(6), 2);
        assert_eq!(rows.row_of(9), 3);
        assert_eq!(rows.position(3), point(Pixels::ZERO, px(20.)));
        assert_eq!(rows.position(5), point(px(20.), px(20.)));
        assert_eq!(rows.position(9), point(Pixels::ZERO, px(60.)));
    }

    /// Clic : le caractère le plus proche, au milieu des glyphes, dernier
    /// glyphe compris (défaut de `closest_index_for_x`) ; au-delà de la fin
    /// d'une ligne repliée, on reste sur elle.
    #[test]
    fn a_click_lands_on_the_closest_character() {
        let rows = sample();
        assert_eq!(rows.index_at(point(px(4.), px(5.))), 0);
        assert_eq!(rows.index_at(point(px(6.), px(5.))), 1);
        // Dernier glyphe de « cd » : moitié gauche, moitié droite.
        assert_eq!(rows.index_at(point(px(14.), px(25.))), 4);
        assert_eq!(rows.index_at(point(px(16.), px(25.))), 5);
        // Au-delà de la fin de « ab  », ligne repliée.
        assert_eq!(rows.index_at(point(px(90.), px(5.))), 2);
        // Au-dessus et au-dessous du texte.
        assert_eq!(rows.index_at(point(px(6.), px(-30.))), 1);
        assert_eq!(rows.index_at(point(px(6.), px(500.))), 9);
    }

    /// Flèches : même abscisse visée, début et fin du texte au bord.
    #[test]
    fn arrows_keep_the_column() {
        let rows = sample();
        assert_eq!(rows.vertical(1, px(10.), Direction::Down), Some(4));
        assert_eq!(rows.vertical(4, px(10.), Direction::Down), Some(7));
        assert_eq!(rows.vertical(7, px(10.), Direction::Down), Some(9));
        assert_eq!(rows.vertical(9, px(10.), Direction::Down), Some(9));
        assert_eq!(rows.vertical(7, px(10.), Direction::Up), Some(4));
        assert_eq!(rows.vertical(1, px(10.), Direction::Up), Some(0));
        // Colonne plus loin que la ligne visée : sa fin.
        assert_eq!(rows.vertical(2, px(90.), Direction::Down), Some(5));
    }

    /// Mise en forme échouée : aucune ligne, rien ne panique.
    #[test]
    fn no_rows_when_shaping_failed() {
        let rows = Rows::default();
        assert!(rows.is_empty());
        assert_eq!(rows.count(), 1);
        assert_eq!(rows.index_at(point(px(5.), px(5.))), 0);
        assert_eq!(rows.vertical(0, Pixels::ZERO, Direction::Down), None);
        assert_eq!(rows.position(3), point(Pixels::ZERO, Pixels::ZERO));
    }
}
