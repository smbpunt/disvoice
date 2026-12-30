//! Themes in the "Appearance" tab (F494, F498 to F504): the menu, the
//! preview, the import, and all that can be wrong in a theme file, said for
//! someone who does not write programs.

use disvoice_theme::{Problem, ProblemKind};

use super::{Lang, en, fr};
use crate::app::{ImportRefusal, ThemeFault, ThemeWarningView};

/// Text of the themes, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeLabel {
    /// Button that opens the file picker (F503).
    Import,
    /// Shown while the file is read, checked and written.
    Importing,
    /// Confirms the replacement of a theme of the same name.
    Replace,
    /// Title of the list of the imported themes.
    ImportedTitle,
    /// Name of a theme whose file no longer tells it.
    Unnamed,
    /// The chosen theme is no longer in the client folder.
    Gone,
    /// Box that holds the backdrop still (F498).
    FixedBackdrop,
    /// Box that keeps the theme of the member on every server (F510).
    IgnoreServerThemes,
    /// Title of the preview (F494).
    Preview,
    /// Sample of a title, in the preview.
    SampleTitle,
    /// Sample of a section title.
    SampleSection,
    /// Sample of a message.
    SampleBody,
    /// Sample of a caption.
    SampleDetail,
    /// Sample of a link.
    SampleLink,
    /// Sample of a button.
    SampleButton,
}

impl ThemeLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::themes::label(self),
            Lang::En => en::themes::label(self),
        }
    }
}

/// Sentence about the themes, with what it names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ThemeText<'a> {
    /// Replace the theme of this name (F503)?
    AskReplace(&'a str),
    /// Tooltip of the trash of a theme (F504): what is lost, and what stays.
    /// `None` when its file no longer tells its name.
    RemoveHint(Option<&'a str>),
    /// The theme could not be removed, and what the system says.
    NotRemoved(&'a str),
    /// Imported and applied.
    Imported(Option<&'a str>),
    /// This many texts of the imported theme are hard to read (F501).
    HardToRead(usize),
    /// Nothing imported, and why (F500, F503).
    Refused(&'a ImportRefusal),
    /// Line of the file and key of a problem.
    Place(&'a Problem),
    /// What is wrong there, and what to do.
    Problem(&'a ProblemKind),
    /// This many problems are not listed (F500).
    MoreProblems(usize),
    /// A text that is hard to read.
    Warning(&'a ThemeWarningView),
    /// Why a theme of the menu is greyed, in a few words (F504).
    FaultInMenu(ThemeFault),
    /// The same, with what to do.
    Fault(ThemeFault),
    /// The chosen theme does not apply, for the reason given.
    NotApplied(&'a str),
}

impl ThemeText<'_> {
    /// Text in the requested language.
    pub(crate) fn text(self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::themes::text(self),
            Lang::En => en::themes::text(self),
        }
    }
}

#[cfg(test)]
#[path = "themes_tests.rs"]
mod tests;
