//! Imported themes, in the "Appearance" tab (F500 to F504): a file chosen is
//! read and prepared outside the engine task, then written, then applied; the
//! model says what is asked, refused or reported on the way. An import goes
//! on when the tab is left, and what it has to say waits there.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_theme::ContrastWarning;

use super::super::backdrop::BackdropPicture;
use super::super::command::Command;
use super::super::intent::{SettingsTab, ThemeIntent};
use super::super::interface_prefs::ThemeChoice;
use super::super::themes::import::{ImportRefusal, PreparedTheme};
use super::super::themes::library::{Arrival, ImportedId, ThemeFault};
use super::AppModel;

/// What the imported themes have in progress, one thing at a time.
#[derive(Debug, Clone, Default)]
pub(crate) enum ThemeWork {
    #[default]
    Idle,
    /// The file is read and prepared under this ticket, or its theme written.
    Busy(u64),
    /// "Replace the theme of the same name?" (F503).
    Replacing(Arc<PreparedTheme>),
    /// Nothing imported, and why.
    Refused(ImportRefusal),
    /// The file of a theme could not be erased; what the system says of it.
    NotRemoved(String),
    /// Imported and applied, with the texts that are hard to read (F501).
    Imported(ImportedId, Vec<ContrastWarning>),
}

impl AppModel {
    pub(super) fn theme_intent(&mut self, action: ThemeIntent) -> Vec<Command> {
        match action {
            ThemeIntent::Import(path) => return self.import_theme(path),
            ThemeIntent::ConfirmReplace => return self.replace_theme(),
            ThemeIntent::Remove(id) => return self.forget_theme(id),
            ThemeIntent::Dismiss => self.dismiss_theme_work(),
        }
        Vec::new()
    }

    /// Can this theme be removed from the "Appearance" tab now? Not while
    /// another is being read or written.
    pub(crate) fn removable_theme(&self, id: ImportedId) -> bool {
        self.settings_tab() == Some(SettingsTab::Appearance)
            && self.themes.imported.entry(id).is_some()
            && !matches!(self.theme_work, ThemeWork::Busy(_))
    }

    /// Second press on the trash of a theme (F504). What the last import
    /// said is read; a question it asks stays.
    fn forget_theme(&mut self, id: ImportedId) -> Vec<Command> {
        if !self.removable_theme(id) {
            return Vec::new();
        }
        if !matches!(self.theme_work, ThemeWork::Replacing(_)) {
            self.dismiss_theme_work();
        }
        vec![Command::ForgetTheme(id)]
    }

    /// A file chosen in the system picker; another one being read is given up.
    fn import_theme(&mut self, path: PathBuf) -> Vec<Command> {
        let ticket = self.revisions.next();
        self.theme_work = ThemeWork::Busy(ticket);
        vec![Command::PrepareTheme { ticket, path }]
    }

    /// The theme prepared under `ticket`, or refused: written if nothing is
    /// to be asked. That of an import given up is dropped.
    pub(crate) fn theme_prepared(
        &mut self,
        ticket: u64,
        outcome: Result<PreparedTheme, ImportRefusal>,
    ) -> Vec<Command> {
        if let Some(server) = self.admin_themes.awaiting(ticket) {
            self.server_theme_prepared(server, outcome);
            return Vec::new();
        }
        if !matches!(self.theme_work, ThemeWork::Busy(awaited) if awaited == ticket) {
            return Vec::new();
        }
        let theme = match outcome {
            Ok(theme) => Arc::new(theme),
            Err(refusal) => {
                self.theme_work = ThemeWork::Refused(refusal);
                return Vec::new();
            }
        };
        match self.themes.imported.arrival(&theme) {
            Arrival::Welcome => return vec![Command::SaveTheme(theme)],
            Arrival::Replaces => self.theme_work = ThemeWork::Replacing(theme),
            Arrival::Full => self.theme_work = ThemeWork::Refused(ImportRefusal::Full),
        }
        Vec::new()
    }

    /// "Replace": the former theme goes when the new one is written.
    fn replace_theme(&mut self) -> Vec<Command> {
        match std::mem::take(&mut self.theme_work) {
            ThemeWork::Replacing(theme) => {
                self.theme_work = ThemeWork::Busy(self.revisions.next());
                vec![Command::SaveTheme(theme)]
            }
            other => {
                self.theme_work = other;
                Vec::new()
            }
        }
    }

    /// The theme has been written: it applies (F503). Or the disk refused it:
    /// nothing changes.
    pub(crate) fn theme_saved(
        &mut self,
        theme: &PreparedTheme,
        result: Result<(), String>,
    ) -> Vec<Command> {
        if let Err(why) = result {
            self.theme_work = ThemeWork::Refused(ImportRefusal::NotKept(why));
            return Vec::new();
        }
        self.themes.imported.put(theme);
        let id = theme.id();
        self.theme_work = ThemeWork::Imported(id, theme.warnings.clone());
        self.set_theme(ThemeChoice::Imported(id))
    }

    /// The file of a theme has been erased, or not. Chosen, "System" takes its
    /// place (F504).
    pub(crate) fn theme_forgotten(
        &mut self,
        id: ImportedId,
        result: Result<(), String>,
    ) -> Vec<Command> {
        if let Err(why) = result {
            self.theme_work = ThemeWork::NotRemoved(why);
            return Vec::new();
        }
        self.themes.imported.remove(id);
        if self.interface.theme == ThemeChoice::Imported(id) {
            self.set_theme(ThemeChoice::System)
        } else {
            Vec::new()
        }
    }

    /// The image of the chosen theme, read again, or why its file no longer
    /// can be: "System" then applies, and the choice is kept (F504).
    pub(crate) fn theme_picture_read(
        &mut self,
        id: ImportedId,
        read: Result<BackdropPicture, ThemeFault>,
    ) {
        match read {
            Ok(picture) => self.themes.imported.hold(id, picture),
            Err(fault) => self.themes.imported.spoil(id, fault),
        }
    }

    /// `theme` is chosen: the report of the import of another is out of date.
    pub(super) fn forget_import_report(&mut self, theme: ThemeChoice) {
        let outdated = matches!(self.theme_work, ThemeWork::Imported(id, _)
            if theme != ThemeChoice::Imported(id));
        if outdated {
            self.theme_work = ThemeWork::Idle;
        }
    }

    /// Escape in the "Appearance" tab: gives up the question asked. `false`
    /// if there was none.
    pub(super) fn cancel_theme_question(&mut self) -> bool {
        let asked = matches!(self.theme_work, ThemeWork::Replacing(_))
            && self.settings_tab() == Some(SettingsTab::Appearance);
        if asked {
            self.theme_work = ThemeWork::Idle;
        }
        asked
    }

    /// The settings are about to close: what their "Appearance" tab asked or
    /// said has been seen.
    pub(super) fn appearance_left(&mut self) {
        if self.settings_tab() == Some(SettingsTab::Appearance) {
            self.dismiss_theme_work();
        }
    }

    /// The question or the report is closed; an import goes on.
    pub(super) fn dismiss_theme_work(&mut self) {
        if !matches!(self.theme_work, ThemeWork::Busy(_)) {
            self.theme_work = ThemeWork::Idle;
        }
    }
}
