//! List of the interface sounds of the "Audio and microphone" tab (F357 to
//! F359): the five categories, each with its switch, its sounds with
//! their own switch and their "Listen" button.

use super::super::intent::{CueIntent, Intent};
use super::super::model::AppModel;
use crate::audio::{CueCategory, CueKind, Toggle};
use crate::i18n::CueLabel;

/// A category of sounds and its switch (F357, F358).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueCategoryView {
    /// The category, to tell the identifiers of the interface apart.
    pub category: CueCategory,
    /// Title of the category.
    pub title: String,
    /// Switch of the category on.
    pub on: bool,
    /// Action of its switch.
    pub toggle: Intent,
    /// Its sounds, in display order.
    pub cues: Vec<CueRowView>,
}

/// A sound, its switch and its "Listen" button (F357, F359).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueRowView {
    /// The sound, to tell the identifiers of the interface apart.
    pub kind: CueKind,
    /// Name of the sound.
    pub label: String,
    /// Own switch of the sound on, whatever its category.
    pub on: bool,
    /// Muted by the switch of its category: the switch is drawn dimmed,
    /// still clickable (F358).
    pub dimmed: bool,
    /// Action of its switch.
    pub toggle: Intent,
    /// Label of the "Listen" button.
    pub listen_label: String,
    /// Action of the "Listen" button: plays even switched off (F359).
    pub listen: Intent,
}

/// The categories and their sounds, in the order of F357.
pub(super) fn cue_sections(model: &AppModel) -> Vec<CueCategoryView> {
    let switches = &model.prefs.cues;
    let lang = model.lang();
    CueCategory::ALL
        .into_iter()
        .map(|category| {
            let on = switches.category(category) == Toggle::On;
            CueCategoryView {
                category,
                title: CueLabel::Category(category).text(lang).to_owned(),
                on,
                toggle: Intent::Cues(CueIntent::ToggleCategory(category)),
                cues: category
                    .cues()
                    .map(|kind| CueRowView {
                        kind,
                        label: CueLabel::Cue(kind).text(lang).to_owned(),
                        on: switches.cue(kind) == Toggle::On,
                        dimmed: !on,
                        toggle: Intent::Cues(CueIntent::ToggleCue(kind)),
                        listen_label: CueLabel::Listen.text(lang).to_owned(),
                        listen: Intent::Cues(CueIntent::Listen(kind)),
                    })
                    .collect(),
            }
        })
        .collect()
}
