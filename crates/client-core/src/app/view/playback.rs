//! What becomes of the player of the videos (F530 to F536), for the call view.

use super::super::model::AppModel;
use super::super::playback::Following;
use super::super::states::ServerStates;
use super::super::video_plan::PlayerHidden;
use crate::player::PlayerFault;

/// The player here, once "Watch" was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerStatus {
    /// YouTube is not contacted yet: the agreement is asked for (F531).
    AwaitsAgreement,
    /// Off the screen and paused, and why (F533).
    Hidden(PlayerHidden),
    /// The page or the video loads.
    Loading,
    /// The system wants a click in the player first.
    NeedsClick,
    /// With the others.
    Playing,
    /// Paused by the person, for them alone: "Join again" (F534).
    Alone,
    /// Three jumps did not bring it back: "Synchronize again" (F534).
    Behind,
    /// YouTube refuses this video here (F536).
    Refused,
    /// It does not work here, and only here.
    Broken,
}

pub(super) fn status(model: &AppModel, states: &dyn ServerStates) -> Option<PlayerStatus> {
    let Some(watch) = &model.playback.watch else {
        let asked = model.playback.asked.is_some();
        return asked.then_some(PlayerStatus::AwaitsAgreement);
    };
    let Some(open) = &watch.player else {
        if !model.watches_a_video(states) {
            return None;
        }
        return Some(match watch.failed {
            Some((_, PlayerFault::Refused)) => PlayerStatus::Refused,
            Some((_, PlayerFault::Broken)) => PlayerStatus::Broken,
            None => hidden(model, states).unwrap_or(PlayerStatus::Loading),
        });
    };
    let shown = || match open.viewer.following() {
        Following::Starting if open.needs_click => PlayerStatus::NeedsClick,
        Following::Starting => PlayerStatus::Loading,
        Following::Together => PlayerStatus::Playing,
        Following::Alone => PlayerStatus::Alone,
        Following::Behind => PlayerStatus::Behind,
    };
    Some(hidden(model, states).unwrap_or_else(shown))
}

fn hidden(model: &AppModel, states: &dyn ServerStates) -> Option<PlayerStatus> {
    model.player_hidden(states).map(PlayerStatus::Hidden)
}
