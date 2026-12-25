//! Imported themes of the "Appearance" tab (F500 to F504): those of the menu,
//! and what an import or a removal asks or says.

use disvoice_theme::ThemeName;

use super::super::intent::{Intent, ThemeIntent};
use super::super::interface_prefs::ThemeChoice;
use super::super::model::AppModel;
use super::super::model::themes::ThemeWork;
use super::super::themes::import::ImportRefusal;
use super::super::themes::library::{Entry, ImportedId, ThemeFault};

/// An imported theme, in the order of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedThemeView {
    /// Its name; `None` when its file is too damaged to tell.
    pub name: Option<String>,
    /// It is the chosen one, applied or not.
    pub selected: bool,
    /// What choosing it sends, or why it cannot be applied (F504).
    pub choose: Result<Intent, ThemeFault>,
    /// Asks to remove it.
    pub remove: Intent,
}

/// What the imported themes have in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeWorkView {
    /// Nothing.
    Idle,
    /// A theme is being read, checked and written.
    Importing,
    /// Another theme has this name: replace it (F503)?
    /// [`ThemeIntent::ConfirmReplace`] or [`ThemeIntent::Dismiss`].
    AskReplace {
        /// The name, as the new one writes it.
        name: String,
    },
    /// Remove this theme (F504)? [`ThemeIntent::ConfirmRemove`] or
    /// [`ThemeIntent::Dismiss`].
    AskRemove {
        /// Its name, if its file tells it.
        name: Option<String>,
    },
    /// Nothing imported, and why; every problem is there (F500).
    Refused(ImportRefusal),
    /// The theme could not be removed; what the system says of it.
    NotRemoved(String),
    /// Imported and applied.
    Imported {
        /// Its name.
        name: Option<String>,
        /// Its texts that are hard to read (F501).
        warnings: Vec<ThemeWarningView>,
    },
}

/// A text under 4.5:1 (F501).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeWarningView {
    /// Path of its color in the file: `colors.faint`.
    pub text: String,
    /// Path of the color it is read on, at worst.
    pub on: String,
    /// Its contrast there in tenths, rounded down: 44 for 4.49.
    pub tenths: u8,
}

pub(super) fn imported(model: &AppModel) -> Vec<ImportedThemeView> {
    let entries = model.themes.imported.entries().iter();
    entries.map(|entry| theme(model, entry)).collect()
}

fn theme(model: &AppModel, entry: &Entry) -> ImportedThemeView {
    let choice = ThemeChoice::Imported(entry.id);
    ImportedThemeView {
        name: entry.name.as_ref().map(ThemeName::to_string),
        selected: model.interface.theme == choice,
        choose: match entry.content {
            Ok(_) => Ok(Intent::SetTheme(choice)),
            Err(fault) => Err(fault),
        },
        remove: Intent::Theme(ThemeIntent::Remove(entry.id)),
    }
}

pub(super) fn work(model: &AppModel) -> ThemeWorkView {
    match &model.theme_work {
        ThemeWork::Idle => ThemeWorkView::Idle,
        ThemeWork::Busy(_) => ThemeWorkView::Importing,
        ThemeWork::Replacing(theme) => ThemeWorkView::AskReplace {
            name: theme.name().to_string(),
        },
        ThemeWork::Removing(id) => ThemeWorkView::AskRemove {
            name: name(model, *id),
        },
        ThemeWork::Refused(refusal) => ThemeWorkView::Refused(refusal.clone()),
        ThemeWork::NotRemoved(why) => ThemeWorkView::NotRemoved(why.clone()),
        ThemeWork::Imported(id, warnings) => ThemeWorkView::Imported {
            name: name(model, *id),
            warnings: warnings
                .iter()
                .map(|warning| ThemeWarningView {
                    text: warning.text.clone(),
                    on: warning.on.clone(),
                    // From 1 to 21: a byte holds its tenths.
                    tenths: (warning.ratio * 10.0) as u8,
                })
                .collect(),
        },
    }
}

fn name(model: &AppModel, id: ImportedId) -> Option<String> {
    let entry = model.themes.imported.entry(id)?;
    entry.name.as_ref().map(ThemeName::to_string)
}
