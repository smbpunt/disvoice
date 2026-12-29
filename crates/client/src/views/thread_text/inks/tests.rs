//! Inks of the selection: runs and regions, without a window.

use gpui::{UnderlineStyle, black, blue, font, px, red, white};

use super::*;

fn run(len: usize, family: &'static str, color: Hsla) -> TextRun {
    TextRun {
        len,
        font: font(family),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// F560: the selected text is cut for the shaping where it was without a
/// selection, and nowhere else: the glyphs do not move.
#[test]
fn the_ink_of_the_selection_cuts_no_text() {
    let underlined = TextRun {
        underline: Some(UnderlineStyle {
            color: Some(red()),
            ..UnderlineStyle::default()
        }),
        ..run(2, "a", black())
    };
    let runs = [
        run(5, "a", black()),
        run(4, "a", black()),
        run(3, "a", blue()),
        run(1, "b", blue()),
        run(1, "b", red()),
        underlined,
    ];
    let lit = inked(&runs, white());
    assert_eq!(lit.len(), runs.len());
    for (old, new) in runs.iter().zip(&lit) {
        assert_eq!((old.len, &old.font), (new.len, &new.font));
        assert_eq!(new.color, white());
    }
    for (old, new) in runs.windows(2).zip(lit.windows(2)) {
        assert_eq!(same_look(&old[0], &old[1]), same_look(&new[0], &new[1]));
    }
    let line = lit[5].underline.and_then(|line| line.color);
    assert_eq!(line, Some(white()));
}

/// F560: selected or not, each point of the text is painted once, in the ink
/// of what it shows.
#[test]
fn the_regions_cover_the_text_once() {
    // Lines "abc" wrapped before "de", "fg" and "", 10 points a character.
    let rows = Rows::of_test(&[(5, vec![3]), (2, vec![]), (0, vec![])], px(20.));
    let origin = point(px(100.), px(40.));
    let outer = Bounds::from_corners(point(px(0.), px(0.)), point(px(300.), px(300.)));
    for selected in [vec![1..2, 4..7], vec![0..9, 9..9], vec![3..5, 6..7]] {
        let split = regions(&rows, &selected, origin, outer).unwrap();
        for (x, y) in (0..30).flat_map(|x| (0..30).map(move |y| (x, y))) {
            let at = point(px(10. * x as f32 + 5.), px(10. * y as f32 + 5.));
            let holds: Vec<bool> = split
                .iter()
                .filter(|(region, _)| region.contains(&at))
                .map(|(_, taken)| *taken)
                .collect();
            assert_eq!(holds.len(), 1, "{at:?}, {selected:?}");
            let shown = match (y, x) {
                (4..6, 10..13) => x - 10,
                (6..8, 10..12) => 3 + x - 10,
                (8..10, 10..12) => 6 + x - 10,
                _ => continue,
            };
            let expected = selected.iter().any(|range| range.contains(&shown));
            assert_eq!(holds[0], expected, "byte {shown}, {selected:?}");
        }
    }
}

/// F560: a text partly out of the thread, above it or on its side, keeps the
/// ink of what is shown; lines wholly selected make a single region.
#[test]
fn a_text_cut_by_the_edge_of_the_thread_has_its_regions() {
    let rows = Rows::of_test(&[(12, vec![3, 6, 9])], px(20.));
    let outer = Bounds::from_corners(point(px(0.), px(0.)), point(px(300.), px(300.)));
    let whole = Range { start: 0, end: 12 };
    let split = |origin| regions(&rows, std::slice::from_ref(&whole), origin, outer).unwrap();
    let taken = |split: &[(Bounds<Pixels>, bool)], at| {
        split
            .iter()
            .any(|(region, taken)| *taken && region.contains(&at))
    };
    let above = split(point(px(10.), px(-30.)));
    assert!(taken(&above, point(px(15.), px(15.))));
    assert_eq!(above.len(), 3, "{above:?}");
    let beside = split(point(px(-5.), px(10.)));
    assert!(taken(&beside, point(px(2.), px(15.))));
}
