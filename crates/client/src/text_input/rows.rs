//! Visual lines of a text: the composer (F197) and the messages of the
//! thread (F560). The written lines, wrapped at the width of the text, read
//! from the `wrap_boundaries` of GPUI (approach chosen by T56). They serve
//! the drawing of the caret and of the selection, clicks, up and down arrows
//! and the system input methods.
//!
//! Two defects of GPUI 0.2.2 are avoided here: `closest_index_for_x` returns
//! the end of the line for any point of its last glyph (we compare to the
//! middle of each character, end of line included), and
//! `position_for_index` places a wrap position at the end of the
//! previous line (here it belongs to the line it starts).

use std::ops::Range;

use gpui::{Bounds, Pixels, Point, WrapBoundary, WrappedLine, point};

/// Direction of a vertical arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Up,
    Down,
}

/// A visual line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    /// Bytes of the text it covers, without the line break.
    pub(crate) range: Range<usize>,
    /// Left edge of each drawn character (byte, x from the
    /// start of the visual line), then the end of the line.
    pub(crate) stops: Vec<(usize, Pixels)>,
    /// Last visual line of its written line: the position of its end
    /// belongs to it (otherwise it is the start of the next line).
    pub(crate) last: bool,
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
    pub(crate) fn end_x(&self) -> Pixels {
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

    /// Edge of a character closest to x `x`, the end of a wrapped line
    /// included.
    fn edge_at(&self, x: Pixels) -> usize {
        self.stops
            .iter()
            .min_by(|(_, a), (_, b)| distance(*a, x).total_cmp(&distance(*b, x)))
            .map_or(self.range.start, |(index, _)| *index)
    }

    /// Start of the character at x `x`: the first or the last one beyond
    /// the text.
    fn character_at(&self, x: Pixels) -> usize {
        let characters = self.stops.len().saturating_sub(1);
        self.stops[..characters]
            .iter()
            .filter(|(_, left)| *left <= x)
            .max_by(|(_, a), (_, b)| f32::from(*a).total_cmp(&f32::from(*b)))
            .map_or(self.range.start, |(index, _)| *index)
    }
}

/// Visual lines of a shaped text.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Rows {
    rows: Vec<Row>,
    line_height: Pixels,
}

impl Rows {
    /// Visual lines of the written lines shaped by
    /// `shape_text` (one `WrappedLine` per written line, separated by a
    /// `\n` in the text).
    pub(crate) fn from_lines(lines: &[WrappedLine], line_height: Pixels) -> Self {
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

    /// Written lines of one-byte characters of 10 points, with their wraps.
    #[cfg(test)]
    pub(crate) fn of_test(lines: &[(usize, Vec<usize>)], line_height: Pixels) -> Self {
        let lines = lines.iter().cloned();
        let lines = lines.map(|(len, breaks)| tests::shaped(len, breaks));
        Self::from_shaped(lines, line_height)
    }

    /// No line: shaping failed.
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Number of visual lines, at least one.
    pub(crate) fn count(&self) -> usize {
        self.rows.len().max(1)
    }

    pub(crate) fn line_height(&self) -> Pixels {
        self.line_height
    }

    /// Visual line of a position.
    pub(crate) fn row_of(&self, index: usize) -> usize {
        self.rows
            .iter()
            .position(|row| row.range.contains(&index) || (row.last && row.range.end == index))
            .unwrap_or(self.rows.len().saturating_sub(1))
    }

    /// Top left corner of the caret placed at `index`.
    pub(crate) fn position(&self, index: usize) -> Point<Pixels> {
        let at = self.row_of(index);
        let x = self.rows.get(at).map_or(Pixels::ZERO, |row| row.x(index));
        point(x, self.line_height * at as f32)
    }

    /// Position closest to a point (text coordinates).
    pub(crate) fn index_at(&self, at: Point<Pixels>) -> usize {
        self.row_at(at.y).map_or(0, |row| row.index_at(at.x))
    }

    /// Where a selection dragged to this point goes: as `index_at`, but the
    /// last character of a wrapped line is taken from its right.
    pub(crate) fn edge_at(&self, at: Point<Pixels>) -> usize {
        self.row_at(at.y).map_or(0, |row| row.edge_at(at.x))
    }

    /// Start of the character under this point.
    pub(crate) fn character_at(&self, at: Point<Pixels>) -> usize {
        self.row_at(at.y).map_or(0, |row| row.character_at(at.x))
    }

    fn row_at(&self, y: Pixels) -> Option<&Row> {
        let last = self.rows.len().checked_sub(1)?;
        let row = (y / self.line_height).floor().max(0.) as usize;
        self.rows.get(row.min(last))
    }

    /// One rectangle per visual line touched by `range`, for a text drawn at
    /// `origin`; a line taken to its end overflows by `newline` to show its
    /// line break.
    pub(crate) fn quads(
        &self,
        range: Range<usize>,
        origin: Point<Pixels>,
        newline: Pixels,
    ) -> Vec<Bounds<Pixels>> {
        if range.is_empty() || self.is_empty() {
            return Vec::new();
        }
        let (first, last) = (self.row_of(range.start), self.row_of(range.end));
        let (start, end) = (self.position(range.start), self.position(range.end));
        self.rows
            .iter()
            .enumerate()
            .take(last + 1)
            .skip(first)
            .map(|(at, row)| {
                let left = if at == first { start.x } else { Pixels::ZERO };
                let right = if at == last {
                    end.x
                } else {
                    row.end_x() + newline
                };
                let top = self.line_height * at as f32;
                Bounds::from_corners(
                    origin + point(left, top),
                    origin + point(right, top + self.line_height),
                )
            })
            .collect()
    }

    /// Up or down arrow from `index`, aiming at x `goal`:
    /// beyond the first or the last line, the start or the end
    /// of the text. `None` without lines.
    pub(crate) fn vertical(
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
mod tests;
