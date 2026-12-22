//! Line "priority speaker attenuation" of the "Server" tab of the admin
//! menu (F438), as the server last told it.

use super::super::intent::Step;
use super::super::model::priority_settings::step_attenuation;
use crate::i18n::{Lang, percent};
use crate::state::ServerState;

/// Attenuation of the priority speaker and its two buttons (F438).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttenuationView {
    /// Value of the server, in percent.
    pub value: String,
    /// The attenuation can go down.
    pub can_lower: bool,
    /// The attenuation can go up.
    pub can_raise: bool,
}

pub(super) fn attenuation(state: &ServerState, lang: Lang) -> AttenuationView {
    let current = state.priority_attenuation();
    AttenuationView {
        value: percent(lang, current.percent() as f32),
        can_lower: step_attenuation(current, Step::Down).is_some(),
        can_raise: step_attenuation(current, Step::Up).is_some(),
    }
}
