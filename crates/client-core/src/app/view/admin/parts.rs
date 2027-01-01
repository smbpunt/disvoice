//! Parts that several tabs of the administration page share, as the interface
//! draws them: a list of boxes to tick, a pill, a question.

use disvoice_protocol::{RoleId, RoleInfo, Standing};

use super::super::super::intent::{AdminIntent, Intent, SelectId};
use super::super::super::palette::NamedColor;
use super::super::super::panels::admin::AdminPanel;
use crate::i18n::Lang;
use crate::state::ServerState;

/// A setting whose value is a list of boxes, unfolded under it in the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckListView {
    /// Which one: a name of its own on the page.
    pub id: SelectId,
    /// Title of the setting.
    pub title: String,
    /// What is ticked, in short: "Member +2".
    pub value: String,
    /// The boxes, once unfolded.
    pub rows: Option<Vec<CheckRowView>>,
}

impl CheckListView {
    /// Unfolds the list, or folds it.
    pub fn fold(&self) -> Intent {
        Intent::Admin(AdminIntent::Fold(self.id.clone()))
    }
}

/// A box and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRowView {
    /// Name.
    pub label: String,
    /// Colour of the role it names, if it names one.
    pub color: Option<NamedColor>,
    /// Its box.
    pub state: CheckState,
}

/// State of a box, and what a press does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckState {
    /// Not ticked: this ticks it.
    Off(Intent),
    /// Ticked: this unticks it.
    On(Intent),
    /// Ticked by something else, which this says: greyed, no press.
    Held(String),
}

/// A role in a pill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PillView {
    /// The role it shows.
    pub id: RoleId,
    /// Name.
    pub label: String,
    /// Colour.
    pub color: NamedColor,
    /// Hint of its cross and what it sends; `None`: no cross.
    pub remove: Option<(String, Intent)>,
}

/// A question asked over the page before a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminQuestionView {
    /// Title.
    pub title: String,
    /// What the change does, one paragraph each.
    pub lines: Vec<String>,
    /// Name of the button that says yes.
    pub agree: String,
    /// What it sends; `None` while the server is away.
    pub confirm: Option<Intent>,
}

/// The roles of someone, the highest first; `remove`: the hint of the cross of
/// each and what it sends, if it may be taken away.
pub(in super::super) fn pills(
    state: &ServerState,
    standing: &Standing,
    remove: impl Fn(&RoleInfo) -> Option<(String, Intent)>,
) -> Vec<PillView> {
    let held = state.roles().held(standing);
    held.map(|role| PillView {
        id: role.id,
        label: role.name.to_string(),
        color: role.color.into(),
        remove: remove(role),
    })
    .collect()
}

/// The list `id` of the page, its `rows` built only if it is unfolded.
// Only the tests build one until T276.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn check_list(
    panel: &AdminPanel,
    id: SelectId,
    (title, value): (String, String),
    rows: impl FnOnce() -> Vec<CheckRowView>,
) -> CheckListView {
    let unfolded = panel.unfolded.as_ref() == Some(&id);
    CheckListView {
        id,
        title,
        value,
        rows: unfolded.then(rows),
    }
}

/// The question shown over the page, if any.
pub(super) fn question(panel: &AdminPanel, waits: bool, lang: Lang) -> Option<AdminQuestionView> {
    let asked = panel.question.as_ref()?;
    Some(AdminQuestionView {
        title: asked.title.text(lang).to_owned(),
        lines: asked
            .lines
            .iter()
            .map(|line| line.text(lang).to_owned())
            .collect(),
        agree: asked.agree.text(lang).to_owned(),
        confirm: (!waits).then(|| Intent::Admin(asked.confirm.clone())),
    })
}
