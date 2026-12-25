//! Dropdown (F484), as the interface draws it: its title, the current value,
//! the values offered, and the open list.

use super::super::intent::{Intent, SelectId, SelectIntent, SelectOpening};
use super::super::model::AppModel;

/// A dropdown, open or not. Built by `AppModel::select`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectView {
    /// Which dropdown.
    pub id: SelectId,
    /// Title of the setting.
    pub title: String,
    /// Current value, even when it is not one of those offered.
    pub value: String,
    /// Values offered, in order.
    pub options: Vec<SelectOptionView>,
    /// The open list, `None` when it is closed.
    pub open: Option<OpenSelectView>,
}

/// A value offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOptionView {
    /// Its short name.
    pub label: String,
    /// It is the current value.
    pub chosen: bool,
    /// What choosing it sends; for the current value, only the closing. Or
    /// why it cannot be chosen, in a few words: it is then greyed.
    pub intent: Result<Intent, String>,
}

impl SelectOptionView {
    /// The value `label`, that sends `intent` unless it is already the current
    /// one.
    pub(super) fn new(label: String, chosen: bool, intent: Result<Intent, String>) -> Self {
        let intent = intent.map(|intent| match chosen {
            true => Intent::Select(SelectIntent::Close),
            false => intent,
        });
        Self {
            label,
            chosen,
            intent,
        }
    }
}

/// State of an open list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSelectView {
    /// Number of this opening, the one of `AppView::open_select`.
    pub number: u64,
    /// Place of the value that Enter chooses.
    pub highlighted: Option<usize>,
}

impl SelectView {
    /// What a click on the closed dropdown sends; `None` when there is
    /// nothing to choose.
    pub fn opening(&self) -> Option<Intent> {
        (!self.options.is_empty()).then(|| {
            Intent::Select(SelectIntent::Open(SelectOpening {
                id: self.id.clone(),
                choices: self.choices(),
                current: self.options.iter().position(|option| option.chosen),
            }))
        })
    }

    fn choices(&self) -> Vec<Option<Intent>> {
        self.options
            .iter()
            .map(|option| option.intent.clone().ok())
            .collect()
    }
}

impl AppModel {
    /// Dropdown `id` of the setting `title`: `current` is shown and ticked in
    /// `values`; when it is not one of them it is still shown, and stays
    /// until another is chosen. `label` names a value, `intent` is what
    /// choosing it sends.
    pub(crate) fn select<T: PartialEq>(
        &self,
        id: SelectId,
        title: impl Into<String>,
        current: &T,
        values: impl IntoIterator<Item = T>,
        label: impl Fn(&T) -> String,
        intent: impl Fn(T) -> Intent,
    ) -> SelectView {
        let options = values
            .into_iter()
            .map(|value| {
                let chosen = value == *current;
                SelectOptionView::new(label(&value), chosen, Ok(intent(value)))
            })
            .collect();
        self.select_among(id, title.into(), label(current), options)
    }

    /// Dropdown whose values are already made, some perhaps greyed; `value` is
    /// the current one, offered or not.
    pub(super) fn select_among(
        &self,
        id: SelectId,
        title: String,
        value: String,
        options: Vec<SelectOptionView>,
    ) -> SelectView {
        let mut view = SelectView {
            id,
            title,
            value,
            options,
            open: None,
        };
        view.open = self
            .select
            .number()
            .zip(self.select.highlighted(&view.id, &view.choices()))
            .map(|(number, highlighted)| OpenSelectView {
                number,
                highlighted,
            });
        view
    }
}
