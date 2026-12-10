//! Visual lines of a multi-line field (F197): the written
//! lines, wrapped at the field width, read from the `wrap_boundaries`
//! of GPUI (approach chosen by T56). They serve the drawing of the caret and
//! of the selection, clicks, up and down arrows and the system input
//! methods.
//!
//! Two defects of GPUI 0.2.2 are avoided here: `closest_index_for_x` returns
//! the end of the line for any point of its last glyph (we compare to the
//! middle of each character, end of line included), and
//! `position_for_index` places a wrap position at the end of the
//! previous line (here it belongs to the line it starts).

use std::ops::Range;

use gpui::{Pixels, Point, WrapBoundary, WrappedLine, point};

/// Direction of a vertical arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    Up,
    Down,
}

/// A visual line.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    /// Bytes of the text it covers, without the line break.
    pub(super) range: Range<usize>,
    /// Left edge of each drawn character (byte, x from the
    /// start of the visual line), then the end of the line.
    pub(super) stops: Vec<(usize, Pixels)>,
    /// Last visual line of its written line: the position of its end
    /// belongs to it (otherwise it is the start of the next line).
    pub(super) last: bool,
}

impl Row {
    /// X of a position of the line.
    fn x(&self, index: usize) -> Pixels {
        self.stops
            .iter()
            .find(|(stop, _)| *stop >= index)
            .or(self.stops.last())
            .map_or(Pixels::ZERO, |(_, x)| *x)
    }

    /// End of the drawn line.
    pub(super) fn end_x(&self) -> Pixels {
        self.stops.last().map_or(Pixels::ZERO, |(_, x)| *x)
    }

    /// Position closest to x `x`, at the middle of the
    /// characters. A wrapped line does not return its end, which is the start
    /// of the next one: we stay on the targeted line.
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

/// Visual lines of a shaped text.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Rows {
    rows: Vec<Row>,
    line_height: Pixels,
}

impl Rows {
    /// Visual lines of the written lines shaped by
    /// `shape_text` (one `WrappedLine` per written line, separated by a
    /// `\n` in the text).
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

    /// No line: shaping failed.
    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Number of visual lines, at least one.
    pub(super) fn count(&self) -> usize {
        self.rows.len().max(1)
    }

    pub(super) fn line_height(&self) -> Pixels {
        self.line_height
    }

    pub(super) fn row(&self, row: usize) -> Option<&Row> {
        self.rows.get(row)
    }

    /// Visual line of a position.
    pub(super) fn row_of(&self, index: usize) -> usize {
        self.rows
            .iter()
            .position(|row| row.range.contains(&index) || (row.last && row.range.end == index))
            .unwrap_or(self.rows.len().saturating_sub(1))
    }

    /// Top left corner of the caret placed at `index`.
    pub(super) fn position(&self, index: usize) -> Point<Pixels> {
        let at = self.row_of(index);
        let x = self.rows.get(at).map_or(Pixels::ZERO, |row| row.x(index));
        point(x, self.line_height * at as f32)
    }

    /// Position closest to a point (text coordinates).
    pub(super) fn index_at(&self, at: Point<Pixels>) -> usize {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return 0;
        };
        let row = (at.y / self.line_height).floor().max(0.) as usize;
        self.rows[row.min(last)].index_at(at.x)
    }

    /// Up or down arrow from `index`, aiming at x `goal`:
    /// beyond the first or the last line, the start or the end
    /// of the text. `None` without lines.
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

/// Written line shaped, reduced to what the visual lines read
/// from it: glyphs (byte in the line, x), wraps (rank of the
/// glyph that starts the next visual line, in the sequence of all
/// glyphs), length in bytes and width.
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

/// Rank, in the sequence of all glyphs, of each wrap that GPUI
/// gives as (glyph run, glyph in the run), in order; a
/// wrap outside the glyphs is ignored.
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
    // Increasing and distinct: each visual line is a slice of the
    // glyphs that follows the previous one.
    flat.sort_unstable();
    flat.dedup();
    flat
}

fn distance(a: Pixels, b: Pixels) -> f32 {
    (f32::from(a) - f32::from(b)).abs()
}

/// Visual line made of the glyphs `glyphs` of a written line that
/// starts at byte `base`.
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

    /// Written line of `len` one-byte characters, 10 points each.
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

    /// "ab cd" wrapped before "cd", then "ef", then an empty line.
    fn sample() -> Rows {
        let lines = [shaped(5, vec![3]), shaped(2, vec![]), shaped(0, vec![])];
        Rows::from_shaped(lines, px(20.))
    }

    /// GPUI wraps become visual lines: positions in the
    /// whole text (line break counted), x from the start of
    /// each visual line, last visual line of each
    /// written line marked.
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

    /// Wrap given as (glyph run, glyph): rank in the sequence of
    /// all glyphs; a wrap outside the glyphs is ignored.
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

    /// A wrap position belongs to the line it starts; the
    /// end of a written line to that line.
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

    /// Click: the closest character, at the middle of the glyphs, last
    /// glyph included (defect of `closest_index_for_x`); beyond the end
    /// of a wrapped line, we stay on it.
    #[test]
    fn a_click_lands_on_the_closest_character() {
        let rows = sample();
        assert_eq!(rows.index_at(point(px(4.), px(5.))), 0);
        assert_eq!(rows.index_at(point(px(6.), px(5.))), 1);
        // Last glyph of "cd": left half, right half.
        assert_eq!(rows.index_at(point(px(14.), px(25.))), 4);
        assert_eq!(rows.index_at(point(px(16.), px(25.))), 5);
        // Beyond the end of "ab  ", wrapped line.
        assert_eq!(rows.index_at(point(px(90.), px(5.))), 2);
        // Above and below the text.
        assert_eq!(rows.index_at(point(px(6.), px(-30.))), 1);
        assert_eq!(rows.index_at(point(px(6.), px(500.))), 9);
    }

    /// Arrows: same target x, start and end of the text at the edge.
    #[test]
    fn arrows_keep_the_column() {
        let rows = sample();
        assert_eq!(rows.vertical(1, px(10.), Direction::Down), Some(4));
        assert_eq!(rows.vertical(4, px(10.), Direction::Down), Some(7));
        assert_eq!(rows.vertical(7, px(10.), Direction::Down), Some(9));
        assert_eq!(rows.vertical(9, px(10.), Direction::Down), Some(9));
        assert_eq!(rows.vertical(7, px(10.), Direction::Up), Some(4));
        assert_eq!(rows.vertical(1, px(10.), Direction::Up), Some(0));
        // Column further than the targeted line: its end.
        assert_eq!(rows.vertical(2, px(90.), Direction::Down), Some(5));
    }

    /// Shaping failed: no line, nothing panics.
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
