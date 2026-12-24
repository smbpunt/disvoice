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
    /// What choosing it sends; for the current value, only the closing.
    pub intent: Intent,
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

    fn choices(&self) -> Vec<Intent> {
        self.options
            .iter()
            .map(|option| option.intent.clone())
            .collect()
    }
}

impl AppModel {
    /// Dropdown `id` of the setting `title`: `current` is shown and ticked in
    /// `values`; when it is not one of them it is still shown, and stays
    /// until another is chosen. `label` names a value, `intent` is what
    /// choosing it sends.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "first used by the launcher (T176), which removes this"
        )
    )]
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
                SelectOptionView {
                    label: label(&value),
                    chosen,
                    intent: if chosen {
                        Intent::Select(SelectIntent::Close)
                    } else {
                        intent(value)
                    },
                }
            })
            .collect();
        let mut view = SelectView {
            id,
            title: title.into(),
            value: label(current),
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
