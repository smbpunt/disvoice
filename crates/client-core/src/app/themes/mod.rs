//! The themes the client has at hand: the five of Disvoice, read once at
//! launch by the same code as any other file (F493), and the imported ones
//! (F499 to F504), read by [`import`], kept by [`library`] and [`disk`].
//! Which one applies is said by [`shown`], and nowhere else.
//!
//! A built-in theme that cannot be read is a bug of the build that the tests
//! of `disvoice-theme` catch. Were it to happen all the same, the client
//! starts without that theme, says why in its log, and another takes its
//! place; with none left, the launch fails with a sentence.

pub(crate) mod disk;
mod file;
pub(crate) mod import;
pub(crate) mod library;
mod picture;
mod shown;
mod source;

use std::sync::Arc;

use disvoice_theme::{BuiltIn, Problem, Rejected, Theme};

use super::backdrop::BackdropPicture;
use super::interface_prefs::{Appearance, ThemeChoice};
use library::Library;
use shown::Candidate;

/// None of the themes of Disvoice can be read: nothing can be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no theme of Disvoice can be read, see the log: this build is damaged")]
pub struct NoTheme;

/// The themes that can be applied, one at least.
#[derive(Debug, Clone)]
pub(crate) struct Themes {
    built_in: Vec<(BuiltIn, Arc<Theme>)>,
    /// The first that could be read, when neither the one wanted nor that of
    /// the system could.
    last_resort: Arc<Theme>,
    /// The imported ones; none until [`Self::with_imported`].
    pub(crate) imported: Library,
}

impl Themes {
    /// Reads the five themes of Disvoice.
    pub(crate) fn load() -> Result<Self, NoTheme> {
        Self::readable(BuiltIn::ALL.map(|theme| (theme, theme.theme())))
    }

    /// Keeps those that could be read; the others are logged.
    fn readable(
        read: impl IntoIterator<Item = (BuiltIn, Result<Theme, Rejected>)>,
    ) -> Result<Self, NoTheme> {
        let mut built_in = Vec::new();
        for (name, theme) in read {
            match theme {
                Ok(theme) => built_in.push((name, Arc::new(theme))),
                Err(rejected) => report(name, &rejected),
            }
        }
        let (_, first) = built_in.first().ok_or(NoTheme)?;
        let last_resort = Arc::clone(first);
        Ok(Self {
            built_in,
            last_resort,
            imported: Library::default(),
        })
    }

    /// The same, with the imported themes.
    pub(crate) fn with_imported(self, imported: Library) -> Self {
        Self { imported, ..self }
    }

    fn get(&self, wanted: Candidate) -> Option<&Arc<Theme>> {
        match wanted {
            Candidate::BuiltIn(wanted) => {
                let mut themes = self.built_in.iter();
                themes.find_map(|(name, theme)| (*name == wanted).then_some(theme))
            }
            Candidate::Imported(id) => self.imported.theme(id),
        }
    }

    /// The candidate that applies, with its theme.
    fn applied(&self, choice: ThemeChoice, system: Appearance) -> Option<(Candidate, &Arc<Theme>)> {
        let mut candidates = shown::candidates(choice, system).into_iter();
        candidates.find_map(|candidate| Some((candidate, self.get(candidate)?)))
    }

    /// Can this theme be chosen? An imported one, only while it can be read.
    pub(crate) fn offers(&self, choice: ThemeChoice) -> bool {
        match choice {
            ThemeChoice::Imported(id) => self.imported.theme(id).is_some(),
            ThemeChoice::System
            | ThemeChoice::Light
            | ThemeChoice::Dark
            | ThemeChoice::Neon
            | ThemeChoice::BlackAndRed
            | ThemeChoice::LightLines => true,
        }
    }

    /// Theme to apply for this choice and this system appearance.
    pub(crate) fn shown(&self, choice: ThemeChoice, system: Appearance) -> Arc<Theme> {
        let applied = self.applied(choice, system);
        Arc::clone(applied.map_or(&self.last_resort, |(_, theme)| theme))
    }

    /// Image of the theme that applies, if it has one and once in memory.
    pub(crate) fn picture(
        &self,
        choice: ThemeChoice,
        system: Appearance,
    ) -> Option<BackdropPicture> {
        match self.applied(choice, system)? {
            // No theme of Disvoice has one.
            (Candidate::BuiltIn(_), _) => None,
            (Candidate::Imported(id), _) => self.imported.picture(id).cloned(),
        }
    }

    /// The two themes "System" goes between, light then dark: their backdrops
    /// are prepared ahead, so that the system changes without a flash.
    pub(crate) fn of_system(&self) -> [Arc<Theme>; 2] {
        [Appearance::Light, Appearance::Dark].map(|system| self.shown(ThemeChoice::System, system))
    }
}

/// Logs why a theme of Disvoice is missing, one line per problem.
fn report(name: BuiltIn, rejected: &Rejected) {
    tracing::error!("built-in theme {name:?} left out: {rejected}");
    for Problem { line, key, kind } in rejected.problems() {
        tracing::error!("built-in theme {name:?}, line {line:?}, key \"{key}\": {kind:?}");
    }
}

#[cfg(test)]
#[path = "tests/disk.rs"]
mod disk_tests;
#[cfg(test)]
#[path = "tests/import.rs"]
mod import_tests;
#[cfg(test)]
#[path = "tests/samples.rs"]
pub(crate) mod samples;
#[cfg(test)]
mod tests;
