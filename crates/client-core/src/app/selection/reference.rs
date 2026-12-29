//! Reference text of a message (F560): what is drawn of its text, in one
//! string. The positions of a selection are places in it; the drawing and
//! the copy both read it, so what is copied is what is highlighted.

use std::ops::Range;

use unicode_segmentation::GraphemeCursor;

use super::SelectionUnit;
use crate::app::text_field::units::{line_end, line_start, word_at};
use crate::app::view::{Look, RichBlock, RichLine, RichText};

/// Place, in the reference text of its message, of each text the interface
/// draws: one for each block, one for each item of a list, in the order of
/// the screen. The marks of the lists are not in it.
pub fn part_starts(text: &RichText) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    for part in parts(text) {
        starts.push(at);
        // The line break that separates it from the next one.
        at += part.len() + 1;
    }
    starts
}

/// `range` without what is hidden in it: what a selection of `range`
/// highlights and copies. `hidden` is in order.
pub fn without_hidden(range: Range<usize>, hidden: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut left = Vec::new();
    let mut start = range.start;
    for cover in hidden {
        let end = cover.start.min(range.end);
        if start < end {
            left.push(start..end);
        }
        start = start.max(cover.end);
    }
    if start < range.end {
        left.push(start..range.end);
    }
    left
}

/// A text drawn in one piece.
enum Part<'a> {
    Lines(&'a [RichLine]),
    Code(&'a str),
}

impl Part<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Code(code) => code.len(),
            Self::Lines(lines) => {
                let runs = lines.iter().flat_map(|line| &line.runs);
                let breaks = lines.len().saturating_sub(1);
                runs.map(|run| run.text.len()).sum::<usize>() + breaks
            }
        }
    }
}

fn parts(text: &RichText) -> impl Iterator<Item = Part<'_>> {
    text.blocks.iter().flat_map(|block| match block {
        RichBlock::Paragraph(lines) | RichBlock::Quote(lines) => vec![Part::Lines(lines)],
        RichBlock::Code(code) => vec![Part::Code(code)],
        RichBlock::BulletList(lines) => lines
            .iter()
            .map(|line| Part::Lines(std::slice::from_ref(line)))
            .collect(),
        RichBlock::NumberedList(items) => items
            .iter()
            .map(|item| Part::Lines(std::slice::from_ref(&item.line)))
            .collect(),
    })
}

/// The reference text of a message, and what is hidden in it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Reference {
    text: String,
    /// Masks of the hidden spoilers, in order.
    hidden: Vec<Range<usize>>,
}

impl Reference {
    pub(super) fn of(text: &RichText) -> Self {
        let mut reference = Self::default();
        for (index, part) in parts(text).enumerate() {
            if index > 0 {
                reference.text.push('\n');
            }
            match part {
                Part::Code(code) => reference.text.push_str(code),
                Part::Lines(lines) => reference.push_lines(lines),
            }
        }
        reference
    }

    fn push_lines(&mut self, lines: &[RichLine]) {
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                self.text.push('\n');
            }
            for run in &line.runs {
                let start = self.text.len();
                self.text.push_str(&run.text);
                if matches!(run.look, Look::Hidden(_)) {
                    self.hidden.push(start..self.text.len());
                }
            }
        }
    }

    /// What a selection made by `unit` takes at `at`: nothing but the place
    /// itself, its word, its written line.
    pub(super) fn unit_at(&self, at: usize, unit: SelectionUnit) -> Range<usize> {
        let at = self.boundary(at);
        match unit {
            SelectionUnit::Character => at..at,
            SelectionUnit::Word => word_at(&self.text, at),
            SelectionUnit::Paragraph => line_start(&self.text, at)..line_end(&self.text, at),
        }
    }

    /// What is copied of `range`; empty where all is hidden.
    pub(super) fn copied(&self, range: Range<usize>) -> String {
        let end = range.end.min(self.text.len());
        without_hidden(range.start..end, &self.hidden)
            .into_iter()
            .filter_map(|range| self.text.get(range))
            .collect()
    }

    /// `at` if it is between two characters as they are read, otherwise the
    /// start of the one that holds it: a composed emoji or an accented
    /// letter is taken whole or not at all.
    fn boundary(&self, at: usize) -> usize {
        let len = self.text.len();
        let mut at = at.min(len);
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        let mut cursor = GraphemeCursor::new(at, len, true);
        if cursor.is_boundary(&self.text, 0).unwrap_or(true) {
            return at;
        }
        let start = cursor.prev_boundary(&self.text, 0);
        start.ok().flatten().unwrap_or(at)
    }
}
