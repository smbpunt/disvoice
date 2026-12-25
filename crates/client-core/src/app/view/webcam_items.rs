//! Webcams that are on in a voice channel, in the channel list: an admin turns
//! them off there, where they stop a share (F477). The others see them in the
//! call only.

use disvoice_protocol::{ChannelId, Role, UserId};

use super::super::intent::{Intent, WebcamIntent};
use super::super::model::AppModel;
use super::voice::nickname;
use crate::i18n::WebcamText;
use crate::state::ServerState;

/// Webcam of someone else, as an admin sees it in the channel list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebcamItemView {
    /// Whose.
    pub user: UserId,
    /// "alice's webcam is on".
    pub label: String,
    /// "Turn off".
    pub turn_off: Intent,
}

/// Those of the others in this channel; none if I am not an admin.
pub(super) fn items(
    model: &AppModel,
    state: &ServerState,
    channel: ChannelId,
) -> Vec<WebcamItemView> {
    if state.role() != Role::Admin {
        return Vec::new();
    }
    let on = state.webcams().iter();
    let others =
        on.filter(|webcam| webcam.channel_id == channel && webcam.user_id != state.user_id());
    let items = others.map(|webcam| WebcamItemView {
        user: webcam.user_id,
        label: WebcamText::On(nickname(state, webcam.user_id)).text(model.lang()),
        turn_off: Intent::Webcam(WebcamIntent::StopOther(webcam.user_id)),
    });
    items.collect()
}
