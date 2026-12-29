//! Ink of the selected text (F560): the main ink of the theme, readable on
//! the selection whatever the text was (link, quote, mention).
//!
//! GPUI shapes apart two pieces of text of different colors, and on macOS
//! separates them: a color that changed at the edges of the selection would
//! undo a ligature or a kerning there, and move the rest of the line. So a
//! text is never cut for its selection: it is shaped once more, cut where it
//! already was, all in the ink of the selection, and each of the two is
//! painted in its own regions ([`regions`]).

use std::ops::Range;

use gpui::{Bounds, Hsla, Pixels, Point, TextRun, point};

use crate::text_input::rows::Rows;

/// `runs` in the ink `ink`, separated for GPUI exactly where they were. The
/// background tells apart those that only their colors did: it is not
/// painted with the glyphs.
pub(super) fn inked(runs: &[TextRun], ink: Hsla) -> Vec<TextRun> {
    let mut marked = false;
    let mut out: Vec<TextRun> = Vec::with_capacity(runs.len());
    for (at, run) in runs.iter().enumerate() {
        if at > 0 && !same_look(&runs[at - 1], run) {
            marked = !marked;
        }
        out.push(lit(run, ink, marked));
    }
    out
}

fn lit(run: &TextRun, ink: Hsla, marked: bool) -> TextRun {
    let mut run = TextRun {
        color: ink,
        background_color: marked.then_some(ink),
        ..run.clone()
    };
    if let Some(underline) = &mut run.underline {
        underline.color = Some(ink);
    }
    if let Some(strikethrough) = &mut run.strikethrough {
        strikethrough.color = Some(ink);
    }
    run
}

/// What GPUI compares to shape two runs of one font together.
fn same_look(a: &TextRun, b: &TextRun) -> bool {
    a.color == b.color
        && a.underline == b.underline
        && a.strikethrough == b.strikethrough
        && a.background_color == b.background_color
}

/// Splits `outer` between the selected text and the rest: each region, and
/// whether it is selected. Together they cover it all, once: no glyph is
/// lost nor painted twice. `None` for a line read from right to left, whose
/// positions go backwards: it keeps its own inks.
pub(super) fn regions(
    rows: &Rows,
    selected: &[Range<usize>],
    origin: Point<Pixels>,
    outer: Bounds<Pixels>,
) -> Option<Vec<(Bounds<Pixels>, bool)>> {
    let last = rows.count() - 1;
    let cut = |at: usize| {
        let x = origin.x + rows.position(at).x;
        (rows.row_of(at), x.max(outer.left()).min(outer.right()))
    };
    let edge = |row: usize| origin.y + rows.line_height() * row as f32;
    let cuts = selected.iter().flat_map(|range| [range.start, range.end]);
    let mut from = (0, outer.left());
    let mut taken = false;
    let mut out = Vec::new();
    for to in cuts.map(cut).chain([(last, outer.right())]) {
        if to.0 < from.0 || (to.0 == from.0 && to.1 < from.1) {
            return None;
        }
        for row in from.0..=to.0 {
            let left = if row == from.0 { from.1 } else { outer.left() };
            let right = if row == to.0 { to.1 } else { outer.right() };
            // What goes over the first and the last line belongs to them.
            let top = if row == 0 { outer.top() } else { edge(row) };
            let bottom = if row == last {
                outer.bottom()
            } else {
                edge(row + 1)
            };
            if left < right && top < bottom {
                let region = Bounds::from_corners(point(left, top), point(right, bottom));
                add(&mut out, region, taken);
            }
        }
        (from, taken) = (to, !taken);
    }
    Some(out)
}

/// Adds a region, joined to the one above if they are of the same width: a
/// long text is painted a few times, not once for each of its lines.
fn add(out: &mut Vec<(Bounds<Pixels>, bool)>, region: Bounds<Pixels>, taken: bool) {
    match out.last_mut() {
        Some((above, same))
            if *same == taken
                && above.bottom() == region.top()
                && above.left() == region.left()
                && above.right() == region.right() =>
        {
            above.size.height += region.size.height;
        }
        Some(_) | None => out.push((region, taken)),
    }
}

#[cfg(test)]
mod tests;
