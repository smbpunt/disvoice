//! Music and videos in the admin menu, as the server last told them: right to
//! launch in a channel (F541), switch in the "Server" tab (F542).

use disvoice_protocol::{ChannelId, FeatureState, PlaybackPolicy};

use super::SelectView;
use crate::app::intent::{AdminIntent, Intent, SelectId};
use crate::app::model::AppModel;
use crate::i18n::AdminLabel;
use crate::state::ServerState;

/// Who may launch in this voice channel.
pub(super) fn channel_right(
    model: &AppModel,
    channel: ChannelId,
    policy: PlaybackPolicy,
) -> SelectView {
    let lang = model.lang();
    model.select(
        SelectId::new(format!("channel-playback-{channel}")),
        AdminLabel::PlaybackTitle.text(lang),
        &policy,
        [
            PlaybackPolicy::Everyone,
            PlaybackPolicy::Admins,
            PlaybackPolicy::Nobody,
        ],
        |policy| AdminLabel::PlaybackPolicy(*policy).text(lang).to_owned(),
        |policy| Intent::Admin(AdminIntent::SetChannelPlayback(channel, policy)),
    )
}

/// Switch of the whole server.
pub(super) fn switch(model: &AppModel, state: &ServerState) -> SelectView {
    let lang = model.lang();
    model.select(
        SelectId::new("server-playback"),
        AdminLabel::PlaybackTitle.text(lang),
        &state.features().playback,
        [FeatureState::Enabled, FeatureState::Disabled],
        |state| AdminLabel::PlaybackSwitch(*state).text(lang).to_owned(),
        |state| Intent::Admin(AdminIntent::SetPlaybackEnabled(state)),
    )
}
