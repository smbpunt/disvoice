//! Visual lines: wraps, clicks, arrows and covered ranges, without a window.

use gpui::px;

use super::*;

/// Written line of `len` one-byte characters, 10 points each.
pub(super) fn shaped(len: usize, breaks: Vec<usize>) -> Shaped {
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

/// F560: a selection takes the last character of a wrapped line, and a double
/// click the character under the pointer, whichever half of it.
#[test]
fn a_selection_reaches_the_end_of_a_wrapped_line() {
    let rows = sample();
    let at = |x, y| point(px(x), px(y));
    assert_eq!(rows.edge_at(at(26., 5.)), 3);
    assert_eq!(rows.edge_at(at(90., 5.)), 3);
    assert_eq!(rows.edge_at(at(24., 5.)), 2);
    assert_eq!(rows.edge_at(at(90., 25.)), 5);
    for (x, y, character) in [
        (-4., 5., 0),
        (1., 5., 0),
        (9., 5., 0),
        (19., 5., 1),
        (90., 5., 2),
        (19., 25., 4),
        (90., 25., 4),
        (4., 65., 9),
    ] {
        assert_eq!(rows.character_at(at(x, y)), character, "{x}, {y}");
    }
    assert_eq!(Rows::default().character_at(at(1., 1.)), 0);
}

/// F197, F560: a rectangle for each visual line, from the start of the
/// range to its end; the lines before the last one show their break.
#[test]
fn a_range_is_covered_line_by_line() {
    let origin = point(px(5.), px(100.));
    let quad = |left: f32, right: f32, row: f32| {
        Bounds::from_corners(
            origin + point(px(left), px(20. * row)),
            origin + point(px(right), px(20. * row + 20.)),
        )
    };
    let quads = |range| sample().quads(range, origin, px(3.));
    assert_eq!(quads(1..2), [quad(10., 20., 0.)]);
    assert_eq!(
        quads(1..7),
        [quad(10., 33., 0.), quad(0., 23., 1.), quad(0., 10., 2.)]
    );
    // To the end of a wrapped line: its last character is covered.
    assert_eq!(quads(2..3)[0], quad(20., 33., 0.));
    assert_eq!(quads(4..4), []);
    assert_eq!(Rows::default().quads(0..4, origin, px(3.)), []);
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
