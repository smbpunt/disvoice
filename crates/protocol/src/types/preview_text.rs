//! Texts of a link preview read from an untrusted page (F415, F416): site
//! name, title, description and channel name. The types refuse a text that
//! breaks the rules; cleaning a page text is the server's job, which builds
//! these types from an already cleaned text.

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::constants::{
    MAX_PREVIEW_COMBINING_MARKS, MAX_PREVIEW_DESCRIPTION_CHARS, MAX_PREVIEW_LABEL_CHARS,
    MAX_PREVIEW_TITLE_CHARS,
};
use crate::error::ValidationError;
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};

/// What `Alphabet::Preview` adds to a one-line trimmed text (F416): no
/// refused character ([`is_refused_in_preview`]), never two blanks in a
/// row, at most `MAX_PREVIEW_COMBINING_MARKS` combining marks in a row.
pub(crate) fn check_preview(field: &'static str, value: &str) -> Result<(), ValidationError> {
    if value.chars().any(is_refused_in_preview) {
        return Err(ValidationError::ForbiddenCharacter { field });
    }
    if value.contains("  ") {
        return Err(ValidationError::Untrimmed { field });
    }
    if longest_mark_run(value) > MAX_PREVIEW_COMBINING_MARKS {
        return Err(ValidationError::ForbiddenCharacter { field });
    }
    Ok(())
}

/// Is this character refused anywhere in a text of a link preview (F416)?
/// Control characters (Cc), format characters (Cf: bidi controls,
/// zero-width characters, U+FEFF, tags), the whole tag block U+E0000 to
/// U+E007F, the line and paragraph separators (U+2028, U+2029) and every
/// blank other than U+0020. The server's cleaning removes or replaces
/// them with the same rule.
pub fn is_refused_in_preview(c: char) -> bool {
    let refused_category = matches!(
        get_general_category(c),
        GeneralCategory::Control
            | GeneralCategory::Format
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
    );
    refused_category || ('\u{E0000}'..='\u{E007F}').contains(&c) || (c.is_whitespace() && c != ' ')
}

/// Is this character a combining mark (Unicode categories Mn, Mc, Me)? A
/// text of a link preview has at most `MAX_PREVIEW_COMBINING_MARKS` of
/// them in a row (F416); the server's cleaning cuts longer runs with the
/// same rule.
pub fn is_preview_mark(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
    )
}

/// Longest run of combining marks of the text.
fn longest_mark_run(value: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for c in value.chars() {
        run = if is_preview_mark(c) { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// Rule of [`PreviewTitle`]: 1 to 150 characters.
#[derive(Debug)]
pub enum PreviewTitleRule {}
impl TextRule for PreviewTitleRule {
    const FIELD: &'static str = "title";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PREVIEW_TITLE_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Preview;
}

/// Rule of [`PreviewDescription`]: 1 to 300 characters.
#[derive(Debug)]
pub enum PreviewDescriptionRule {}
impl TextRule for PreviewDescriptionRule {
    const FIELD: &'static str = "description";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PREVIEW_DESCRIPTION_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Preview;
}

/// Rule of [`PreviewLabel`]: 1 to 64 characters.
#[derive(Debug)]
pub enum PreviewLabelRule {}
impl TextRule for PreviewLabelRule {
    const FIELD: &'static str = "label";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PREVIEW_LABEL_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Preview;
}

/// Title of a page or of a video: 1 to 150 characters of plain text, one
/// line, trimmed, with the rules of `Alphabet::Preview`. Built from an
/// already cleaned text: nothing is cleaned here.
pub type PreviewTitle = BoundedText<PreviewTitleRule>;
/// Description of a page: 1 to 300 characters, same rules.
pub type PreviewDescription = BoundedText<PreviewDescriptionRule>;
/// Site name of a page, or channel name of a video: 1 to 64 characters,
/// same rules.
pub type PreviewLabel = BoundedText<PreviewLabelRule>;
