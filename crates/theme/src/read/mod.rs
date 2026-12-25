//! Reading of a theme file, key by key: nothing stops at the first problem.

mod parts;
mod section;

use toml_edit::Document;

use crate::image::ImageProblem;
use crate::name::ImageName;
use crate::problem::{Log, Problem, ProblemKind, Rejected};
use crate::scan;
use crate::schema::{FORMAT, ROOT};
use crate::theme::Theme;
use parts::Names;
use section::Section;

/// Greatest weight of a theme file, in bytes (F499).
pub const MAX_THEME_BYTES: usize = 16 * 1024;

/// A file read, not judged yet: who has the folder of the file checks the
/// image it names, and the problem of the image joins the others (F500).
#[derive(Debug)]
pub struct Reading {
    theme: Option<Theme>,
    problems: Vec<Problem>,
    image: Option<NamedImage>,
}

/// Image a file names, and the line that names it.
#[derive(Debug, Clone)]
struct NamedImage {
    file: ImageName,
    line: Option<u32>,
}

impl Reading {
    /// Reads a file one imports or receives, whatever its bytes.
    pub fn new(file: &[u8]) -> Self {
        Self::with_names(file, Names::Imported)
    }

    /// Reads one of the themes of Disvoice, which carry reserved names.
    pub(crate) fn built_in(file: &[u8]) -> Self {
        Self::with_names(file, Names::BuiltIn)
    }

    /// Image the theme names, known even when the theme has problems.
    pub fn image(&self) -> Option<&ImageName> {
        self.image.as_ref().map(|image| &image.file)
    }

    /// Adds the problem of the image to those of the file.
    pub fn refuse_image(&mut self, problem: ImageProblem) {
        self.problems.push(Problem {
            line: self.image.as_ref().and_then(|image| image.line),
            key: "backdrop.image.file".to_owned(),
            kind: ProblemKind::Image(problem),
        });
    }

    /// The theme if it has no problem, all its problems otherwise.
    pub fn finish(self) -> Result<Theme, Rejected> {
        match self.theme {
            Some(theme) if self.problems.is_empty() => Ok(theme),
            _ => Err(Rejected::new(self.problems)),
        }
    }

    /// The file as a whole is refused: a single line (F500).
    fn refused(line: Option<u32>, key: &str, kind: ProblemKind) -> Self {
        let key = key.to_owned();
        Self {
            theme: None,
            problems: vec![Problem { line, key, kind }],
            image: None,
        }
    }

    fn with_names(file: &[u8], names: Names) -> Self {
        // Before anything else: all that follows is bounded by it.
        if file.len() > MAX_THEME_BYTES {
            return Self::refused(None, "", ProblemKind::TooHeavy);
        }
        let text = match std::str::from_utf8(file) {
            Ok(text) => text,
            Err(error) => {
                let valid = file.get(..error.valid_up_to()).unwrap_or_default();
                let breaks = valid.iter().filter(|byte| **byte == b'\n').count();
                let line = u32::try_from(breaks + 1).ok();
                return Self::refused(line, "", ProblemKind::Malformed);
            }
        };
        // Some editors start a file with a byte order mark.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let log = Log::new(text);
        if let Err(at) = scan::check(text) {
            return Self::refused(Some(log.line(at)), "", ProblemKind::Malformed);
        }
        match Document::parse(text) {
            Ok(document) => Self::document(&document, names, log),
            Err(error) => {
                let line = error.span().map(|span| log.line(span.start));
                Self::refused(line, "", ProblemKind::Malformed)
            }
        }
    }

    fn document(document: &Document<&str>, names: Names, mut log: Log) -> Self {
        let written = document.get("format").and_then(|item| item.as_integer());
        let newer = written.is_some_and(|format| format > i64::from(FORMAT));
        if newer {
            let span = document.key("format").and_then(|key| key.span());
            let line = span.map(|span| log.line(span.start));
            return Self::refused(line, "format", ProblemKind::NewerFormat);
        }
        // Without a valid number, itself a problem, the file is judged as one
        // of today.
        let format = written
            .and_then(|format| u32::try_from(format).ok())
            .filter(|format| *format >= 1)
            .unwrap_or(FORMAT);
        let root = Section::root(document.as_table(), &ROOT, format, &mut log);
        let (theme, image) = parts::theme(&root, names, &mut log);
        Self {
            theme,
            problems: log.problems,
            image,
        }
    }
}

#[cfg(test)]
mod tests;
