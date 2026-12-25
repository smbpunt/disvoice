//! What is wrong in a theme file (F500), typed: the sentence shown comes from
//! the `i18n` catalogs of the client.

use thiserror::Error;

use crate::image::ImageProblem;
use crate::name::is_invisible;

/// Most problems listed; the others are counted.
pub const MAX_PROBLEMS: usize = 50;
/// Characters kept of a key written in the file.
const MAX_KEY_CHARS: usize = 64;

/// A problem and its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Line of the file, from 1; that of the table for a key it lacks. `None`
    /// when nothing in the file is to blame: a whole table is missing, or
    /// the file is too heavy.
    pub line: Option<u32>,
    /// Path of the key: `colors.text`, `backdrop.blobs[2].x` (counted from
    /// 1); empty for the whole file. A key the format does not know is cut
    /// to 64 characters, its invisible characters replaced.
    pub key: String,
    /// What is wrong.
    pub kind: ProblemKind,
}

/// What is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// Above [`crate::MAX_THEME_BYTES`]. Always alone.
    TooHeavy,
    /// Not UTF-8 TOML, a key written twice, or TOML no theme needs:
    /// multi-line text, tables nested beyond reason. Always alone.
    Malformed,
    /// Made for a later version of Disvoice. Always alone.
    NewerFormat,
    /// Required key that is not there.
    MissingKey,
    /// Key the format does not have.
    UnknownKey,
    /// Value of another type.
    WrongType {
        /// The one expected.
        expected: ValueType,
    },
    /// Neither `#RRGGBB` nor `#RRGGBB 72%`.
    BadColor,
    /// Translucent color where a plain one is needed.
    NotOpaque,
    /// Veil over the image too light.
    VeilTooLight {
        /// Least opacity, in percent.
        min: u8,
    },
    /// Number out of its bounds.
    OutOfRange {
        /// Smallest.
        min: i32,
        /// Greatest.
        max: i32,
    },
    /// Too few or too many tables in a list.
    WrongCount {
        /// Fewest.
        min: i32,
        /// Most.
        max: i32,
    },
    /// Word that is not in the list: unknown font, anchor or grain.
    UnknownChoice {
        /// The list.
        choices: &'static [&'static str],
    },
    /// The stops of a blob do not strictly go from the center to the edge.
    StopsOutOfOrder,
    /// Name empty or too long.
    NameLength {
        /// Most characters.
        max: usize,
    },
    /// Name with an invisible character, a line break or a blank at an end.
    InvisibleName,
    /// Name of a theme of Disvoice.
    ReservedName,
    /// Name of an image with a path, an address or a forbidden character.
    BadImageName,
    /// The image itself is refused.
    Image(ImageProblem),
}

/// Type of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    /// Text between quotes.
    Text,
    /// Whole number.
    Integer,
    /// Table.
    Table,
    /// List of tables.
    Tables,
}

/// A theme file is refused: all its problems, in the order of the lines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid theme, {} problem(s)", .problems.len() + .more)]
pub struct Rejected {
    problems: Vec<Problem>,
    more: usize,
}

impl Rejected {
    /// Keeps the first [`MAX_PROBLEMS`] and counts the others.
    pub(crate) fn new(mut problems: Vec<Problem>) -> Self {
        // Stable: on one line, in the order they were found.
        problems.sort_by_key(|problem| problem.line);
        let more = problems.len().saturating_sub(MAX_PROBLEMS);
        problems.truncate(MAX_PROBLEMS);
        Self { problems, more }
    }

    /// The problems listed, one at least, [`MAX_PROBLEMS`] at most.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// How many others there are.
    pub fn more(&self) -> usize {
        self.more
    }
}

/// Problems found so far, and what turns an offset into a line.
pub(crate) struct Log {
    /// Offset of each line break.
    breaks: Vec<usize>,
    pub(crate) problems: Vec<Problem>,
}

impl Log {
    pub(crate) fn new(text: &str) -> Self {
        let breaks = text.match_indices('\n').map(|(offset, _)| offset);
        Self {
            breaks: breaks.collect(),
            problems: Vec::new(),
        }
    }

    /// Line of an offset, from 1.
    pub(crate) fn line(&self, offset: usize) -> u32 {
        let before = self.breaks.partition_point(|end| *end < offset);
        u32::try_from(before).map_or(u32::MAX, |before| before.saturating_add(1))
    }

    pub(crate) fn add(&mut self, line: Option<u32>, key: String, kind: ProblemKind) {
        self.problems.push(Problem { line, key, kind });
    }
}

/// A key written by the author, safe to show.
pub(crate) fn shown_key(key: &str) -> String {
    if key.is_empty() {
        return "\"\"".to_owned();
    }
    key.chars()
        .take(MAX_KEY_CHARS)
        .map(|c| if is_invisible(c) { '\u{FFFD}' } else { c })
        .collect()
}
