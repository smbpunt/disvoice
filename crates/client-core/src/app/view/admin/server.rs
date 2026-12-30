//! "Server" tab of the administration menu on screen: name, password,
//! attenuation of the priority speaker (F438), music and videos (F542, F546),
//! limits of the videos (F470, F472, F473).

use super::super::super::intent::AdminTab;
use super::super::super::model::AppModel;
use super::super::super::panels::admin::AdminPanel;
use super::super::{
    FieldView, MusicProgramView, SelectView, VideoLimitsView, field_view, playback_admin,
    priority_settings, video_admin,
};
use crate::i18n::AdminLabel;
use crate::state::ServerState;

/// "Server" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminServerView {
    /// Server name.
    pub name: FieldView,
    /// New password.
    pub password: FieldView,
    /// Current access in full words.
    pub access: String,
    /// Attenuation of the priority speaker (F438).
    pub attenuation: SelectView,
    /// Music and videos on or off for the whole server (F542).
    pub playback: SelectView,
    /// State of the music program, once the tab is shown (F546).
    pub music_program: Option<MusicProgramView>,
    /// Limits of the videos, once the tab is shown (F470, F472, F473).
    pub video_limits: Option<VideoLimitsView>,
}

pub(super) fn tab(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> AdminServerView {
    let lang = model.lang();
    let shown = panel.tab == AdminTab::Server;
    AdminServerView {
        name: field_view(&panel.server_tab.name),
        password: field_view(&panel.server_tab.password),
        access: AdminLabel::Access(state.access()).text(lang).to_owned(),
        attenuation: priority_settings::attenuation(model, state),
        playback: playback_admin::switch(model, state),
        music_program: shown.then(|| playback_admin::music_program(state, lang)),
        video_limits: shown.then(|| video_admin::limits(model, state)),
    }
}
