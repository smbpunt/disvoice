//! Themes of the "Appearance" tab (F494, F500 to F504): their menu, the
//! imported ones, and what an import or a removal asks or says.

use disvoice_theme::{ContrastWarning, ThemeName};

use super::super::arming::ArmTarget;
use super::super::intent::{Intent, SelectId, SettingsTab};
use super::super::interface_prefs::ThemeChoice;
use super::super::model::AppModel;
use super::super::model::themes::ThemeWork;
use super::super::themes::import::ImportRefusal;
use super::super::themes::library::{Entry, ImportedId, ThemeFault};
use super::select::{SelectOptionView, SelectView};
use super::{AppView, ConfirmView, ModalView};
use crate::i18n::{CommonLabel, GestureLabel, Lang, SettingsLabel, ThemeLabel, ThemeText};

/// Most characters of the name of a theme inside a sentence: a name comes from
/// a stranger, and has up to 64.
const MAX_SHORT_NAME: usize = 32;

/// An imported theme, in the order of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedThemeView {
    /// Its name; `None` when its file is too damaged to tell.
    pub name: Option<String>,
    /// It is the chosen one, applied or not.
    pub selected: bool,
    /// What choosing it sends, or why it cannot be applied (F504).
    pub choose: Result<Intent, ThemeFault>,
    /// Its trash; none while another is being read or written.
    pub remove: Option<ConfirmView>,
}

/// What the imported themes have in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeWorkView {
    /// Nothing.
    Idle,
    /// A theme is being read, checked and written.
    Importing,
    /// Another theme has this name: replace it (F503)?
    /// [`ThemeIntent::ConfirmReplace`](super::super::intent::ThemeIntent) or
    /// `Dismiss`.
    AskReplace {
        /// The name, as the new one writes it.
        name: String,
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

impl ImportedThemeView {
    /// What the menu and the list call it, whole.
    pub fn label(&self, lang: Lang) -> String {
        let unnamed = || ThemeLabel::Unnamed.text(lang).to_owned();
        self.name.clone().unwrap_or_else(unnamed)
    }

    /// Why it cannot be applied, in a sentence (F504).
    pub fn problem(&self, lang: Lang) -> Option<String> {
        let fault = self.choose.as_ref().err()?;
        Some(ThemeText::Fault(*fault).text(lang))
    }
}

impl AppView {
    /// Does the screen show the preview of a theme (F494, F506)?
    pub fn previews_theme(&self) -> bool {
        self.modal.as_ref().is_some_and(|modal| match modal {
            ModalView::Settings(settings) => settings.tab() == SettingsTab::Appearance,
            ModalView::Admin(_) => self.previewed().is_some(),
            _ => false,
        })
    }
}

impl ThemeWarningView {
    pub(super) fn of(warning: &ContrastWarning) -> Self {
        Self {
            text: warning.text.clone(),
            on: warning.on.clone(),
            // From 1 to 21: a byte holds its tenths.
            tenths: (warning.ratio * 10.0) as u8,
        }
    }

    /// Key of the color the text is read on; `None` for the black around a
    /// video, which is in no theme.
    pub(crate) fn ground(&self) -> Option<&str> {
        (self.on != "video").then_some(self.on.as_str())
    }
}

/// Name of a theme for a sentence, its end replaced by an ellipsis if it is
/// long.
pub(super) fn short_name(name: &str) -> String {
    if name.chars().count() <= MAX_SHORT_NAME {
        return name.to_owned();
    }
    let kept: String = name.chars().take(MAX_SHORT_NAME - 1).collect();
    format!("{}…", kept.trim_end())
}

/// Dropdown of the themes (F494): "System", the five of Disvoice, then the
/// imported ones, greyed with the reason when they cannot be applied (F504).
pub(super) fn menu(model: &AppModel, imported: &[ImportedThemeView]) -> SelectView {
    let lang = model.lang();
    let chosen = model.interface.theme;
    let name = |theme: ThemeChoice| SettingsLabel::Theme(theme).text(lang).to_owned();
    let permanent = ThemeChoice::PERMANENT.into_iter().map(|theme| {
        SelectOptionView::new(name(theme), theme == chosen, Ok(Intent::SetTheme(theme)))
    });
    let others = imported.iter().map(|theme| {
        let choose = theme.choose.clone();
        let choose = choose.map_err(|fault| ThemeText::FaultInMenu(fault).text(lang));
        SelectOptionView::new(theme.label(lang), theme.selected, choose)
    });
    let options: Vec<_> = permanent.chain(others).collect();
    let current = options.iter().find(|option| option.chosen);
    let value = current.map_or_else(|| name(chosen), |option| option.label.clone());
    let title = SettingsLabel::ThemeTitle.text(lang).to_owned();
    model.select_among(SelectId::new("theme"), title, value, options)
}

/// Why the chosen theme does not apply, if it does not (F504): it cannot be
/// read, or its file has gone.
pub(super) fn not_applied(model: &AppModel, imported: &[ImportedThemeView]) -> Option<String> {
    let lang = model.lang();
    if model.themes.offers(model.interface.theme) {
        return None;
    }
    let chosen = imported.iter().find(|theme| theme.selected);
    let why = chosen.and_then(|theme| theme.problem(lang));
    let why = why.unwrap_or_else(|| ThemeLabel::Gone.text(lang).to_owned());
    Some(ThemeText::NotApplied(&why).text(lang))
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
        remove: model
            .removable_theme(entry.id)
            .then(|| removal(model, entry)),
    }
}

/// The trash of a theme; its tooltip says what stays.
fn removal(model: &AppModel, entry: &Entry) -> ConfirmView {
    let lang = model.lang();
    let name = entry.name.as_ref().map(ThemeName::to_string);
    let hint = ThemeText::RemoveHint(name.as_deref().map(short_name).as_deref()).text(lang);
    let label = CommonLabel::Remove.text(lang);
    let question = GestureLabel::DeleteQuestion.text(lang);
    model.confirm_view(ArmTarget::ImportedTheme(entry.id), (label, question, &hint))
}

pub(super) fn work(model: &AppModel) -> ThemeWorkView {
    match &model.theme_work {
        ThemeWork::Idle => ThemeWorkView::Idle,
        ThemeWork::Busy(_) => ThemeWorkView::Importing,
        ThemeWork::Replacing(theme) => ThemeWorkView::AskReplace {
            name: theme.name().to_string(),
        },
        ThemeWork::Refused(refusal) => ThemeWorkView::Refused(refusal.clone()),
        ThemeWork::NotRemoved(why) => ThemeWorkView::NotRemoved(why.clone()),
        ThemeWork::Imported(id, warnings) => ThemeWorkView::Imported {
            name: name(model, *id),
            warnings: warnings.iter().map(ThemeWarningView::of).collect(),
        },
    }
}

fn name(model: &AppModel, id: ImportedId) -> Option<String> {
    let entry = model.themes.imported.entry(id)?;
    entry.name.as_ref().map(ThemeName::to_string)
}
