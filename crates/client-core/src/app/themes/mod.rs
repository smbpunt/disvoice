//! The themes the client has at hand: the five of Disvoice, read once at
//! launch by the same code as any other file (F493). Which one applies is
//! said by [`shown`], and nowhere else.
//!
//! A built-in theme that cannot be read is a bug of the build that the tests
//! of `disvoice-theme` catch. Were it to happen all the same, the client
//! starts without that theme, says why in its log, and another takes its
//! place; with none left, the launch fails with a sentence.

mod shown;

use std::sync::Arc;

use disvoice_theme::{BuiltIn, Problem, Rejected, Theme};

use super::interface_prefs::{Appearance, ThemeChoice};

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
        })
    }

    fn get(&self, wanted: BuiltIn) -> Option<&Arc<Theme>> {
        let mut themes = self.built_in.iter();
        themes.find_map(|(name, theme)| (*name == wanted).then_some(theme))
    }

    /// Theme to apply for this choice and this system appearance.
    pub(crate) fn shown(&self, choice: ThemeChoice, system: Appearance) -> Arc<Theme> {
        let theme = shown::candidates(choice, system)
            .into_iter()
            .find_map(|candidate| self.get(candidate));
        Arc::clone(theme.unwrap_or(&self.last_resort))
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
mod tests;
