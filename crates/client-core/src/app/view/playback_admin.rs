//! Music and videos in the admin menu, as the server last told them: right to
//! launch in a channel (F541), switch and music program in the "Server" tab
//! (F542, F546).

use disvoice_protocol::{ChannelId, CompanionState, FeatureState, PlaybackPolicy};

use super::SelectView;
use crate::app::intent::{AdminChannelIntent, AdminIntent, AdminServerIntent, Intent, SelectId};
use crate::app::model::AppModel;
use crate::i18n::{AdminLabel, Lang, MusicProgramText};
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
        |policy| {
            Intent::Admin(AdminIntent::Channels(
                AdminChannelIntent::SetChannelPlayback(channel, policy),
            ))
        },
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
        |state| {
            Intent::Admin(AdminIntent::Server(AdminServerIntent::SetPlaybackEnabled(
                state,
            )))
        },
    )
}

/// State of the music program (F546).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicProgramView {
    /// "Programme de musique".
    pub title: String,
    /// Connected or not, then the versions.
    pub lines: Vec<String>,
    /// What is wrong with it.
    pub fault: Option<String>,
}

/// As the server last told it.
pub(super) fn music_program(state: &ServerState, lang: Lang) -> MusicProgramView {
    let mut fault = None;
    let lines = match state.music_program() {
        None => vec![MusicProgramText::Reading],
        Some(CompanionState::NotConfigured) => vec![MusicProgramText::NotConfigured],
        Some(CompanionState::Absent) => vec![MusicProgramText::Absent],
        Some(CompanionState::Ready { version, yt_dlp }) => {
            connected(version.to_string(), Some(yt_dlp.to_string()))
        }
        Some(CompanionState::Degraded {
            version,
            yt_dlp,
            reason,
        }) => {
            fault = Some(MusicProgramText::Fault(*reason).text(lang));
            let yt_dlp = yt_dlp.as_ref().map(ToString::to_string);
            connected(version.to_string(), yt_dlp)
        }
    };
    MusicProgramView {
        title: MusicProgramText::Title.text(lang),
        lines: lines.iter().map(|line| line.text(lang)).collect(),
        fault,
    }
}

fn connected(version: String, yt_dlp: Option<String>) -> Vec<MusicProgramText> {
    vec![
        MusicProgramText::Connected,
        MusicProgramText::Version(version),
        MusicProgramText::YtDlp(yt_dlp),
    ]
}
