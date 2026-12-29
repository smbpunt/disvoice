//! What becomes of the player of the videos (F530 to F536) and of the music
//! (F549), for the call view.

use std::time::Duration;

use disvoice_protocol::ChannelId;

use super::super::intent::{Intent, PlaybackIntent};
use super::super::model::AppModel;
use super::super::playback::Following;
use super::super::states::ServerStates;
use super::super::video_plan::PlayerHidden;
use crate::i18n::PlaybackText;
use crate::player::PlayerFault;
use crate::servers::ServerId;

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

impl PlayerStatus {
    /// Something to read or to do beside the video, that does not pass by
    /// itself.
    fn is_trouble(self) -> bool {
        match self {
            Self::Loading | Self::Playing | Self::Hidden(PlayerHidden::NotLaid) => false,
            Self::AwaitsAgreement
            | Self::Hidden(
                PlayerHidden::NoRoom
                | PlayerHidden::Overlay
                | PlayerHidden::WindowReduced
                | PlayerHidden::BehindFullscreen
                | PlayerHidden::UnderWindow
                | PlayerHidden::CallNotShown,
            )
            | Self::NeedsClick
            | Self::Alone
            | Self::Behind
            | Self::Refused
            | Self::Broken => true,
        }
    }
}

/// Does the window of the player say that something is wrong (F528)?
pub(in super::super) fn player_in_trouble(model: &AppModel, states: &dyn ServerStates) -> bool {
    status(model, states).is_some_and(PlayerStatus::is_trouble)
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
            Some((_, PlayerFault::Broken | PlayerFault::NotStarted)) => PlayerStatus::Broken,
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

/// "The music stopped…", in the call of the channel that lost it
/// (F549).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicLostView {
    /// What happened, and how many items are gone.
    pub text: String,
    /// Closes it.
    pub close: Intent,
}

/// The notice of this channel, if its music was lost.
pub(super) fn music_lost(
    model: &AppModel,
    channel: (ServerId, ChannelId),
) -> Option<MusicLostView> {
    let (_, removed) = model.playback.lost.filter(|(at, _)| *at == channel)?;
    Some(MusicLostView {
        text: PlaybackText::MusicLost(removed.get()).text(model.lang()),
        close: Intent::Playback(PlaybackIntent::DismissMusicLost),
    })
}

/// `3:32`, or `1:02:03`.
pub(super) fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
