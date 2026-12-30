//! Dropdown "priority speaker attenuation" of the "Server" tab of the admin
//! menu (F438), as the server last told it. The protocol only takes the
//! steps: every value of the server is in the list.

use disvoice_protocol::{
    MAX_PRIORITY_ATTENUATION_PERCENT, PRIORITY_ATTENUATION_STEP_PERCENT, PriorityAttenuation,
};

use super::SelectView;
use crate::app::intent::{AdminIntent, AdminServerIntent, Intent, SelectId};
use crate::app::model::AppModel;
use crate::i18n::{AdminAction, AdminLabel, percent};
use crate::state::ServerState;

pub(super) fn attenuation(model: &AppModel, state: &ServerState) -> SelectView {
    let lang = model.lang();
    let current = state.priority_attenuation();
    let steps =
        (0..=MAX_PRIORITY_ATTENUATION_PERCENT).step_by(PRIORITY_ATTENUATION_STEP_PERCENT as usize);
    model.select(
        SelectId::new("priority-attenuation"),
        AdminLabel::Action(AdminAction::PriorityAttenuation).text(lang),
        &current,
        steps.filter_map(|value| PriorityAttenuation::from_percent(value).ok()),
        |value| percent(lang, value.percent() as f32),
        |value| {
            Intent::Admin(AdminIntent::Server(AdminServerIntent::SetAttenuation(
                value,
            )))
        },
    )
}
