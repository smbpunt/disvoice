//! Settings of a channel in the administration menu (F583), each in a
//! dropdown (F485), with the value the server last told.

use std::collections::BTreeSet;

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelFormatting, ChannelId, ChannelInfo, ChannelKind, FilePolicy,
    HistoryMode, MAX_BITRATE_KBPS, MIN_BITRATE_KBPS, SharePolicy,
};

use super::super::super::intent::{AdminChannelIntent, AdminIntent, Intent, SelectId};
use super::super::super::model::AppModel;
use super::super::super::panels::admin::AdminPanel;
use super::super::{RemovalView, SelectView, playback_admin, storage, video_admin};
use super::channels;
use crate::i18n::{AdminLabel, FormattingLabel, StorageLabel, TransferLabel};
use crate::state::ServerState;

/// Step between the bitrates offered for a voice channel, in kbit/s (F26).
const BITRATE_STEP: usize = 16;

/// Rights to share the screen or to turn on one's webcam, in order.
pub(in super::super) const POLICIES: [SharePolicy; 3] = [
    SharePolicy::Everyone,
    SharePolicy::Admins,
    SharePolicy::Nobody,
];

/// The values `steps`, and `current` at its place when it is none of them: a
/// value set elsewhere stays shown and ticked.
fn offered(steps: impl Iterator<Item = u32>, current: u32) -> impl Iterator<Item = u32> {
    steps.chain([current]).collect::<BTreeSet<_>>().into_iter()
}

/// Settings of a channel, grouped as they are shown (F583): each applies as
/// soon as it is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSettingsView {
    /// Channel.
    pub id: ChannelId,
    /// Its name.
    pub name: String,
    /// « Canal vocal · Jeux ».
    pub place: String,
    /// Its category, or "No category".
    pub category: SelectView,
    /// Who sees it: everyone or the admins (F73).
    pub audience: SelectView,
    /// Who may send files: everyone, admins, nobody (F236).
    pub files: SelectView,
    /// History: full or since arrival (F57).
    pub history: SelectView,
    /// Chat formatting: enabled or disabled (F199).
    pub formatting: SelectView,
    /// How long the files stay (F258).
    pub keep_files: SelectView,
    /// How long the messages stay (F258).
    pub keep_messages: SelectView,
    /// "Forever" for both means no automatic cleanup (F270).
    pub keep_hint: String,
    /// What a shorter duration would remove, before it is applied (F258).
    pub removal: Option<RemovalView>,
    /// What only a voice channel has.
    pub voice: Option<VoiceSettingsView>,
}

/// Settings of a voice channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceSettingsView {
    /// Bitrate (F26).
    pub bitrate: SelectView,
    /// Right to share the screen (F119).
    pub share: SelectView,
    /// Right to turn on one's webcam (F469).
    pub webcam: SelectView,
    /// Right to launch music and videos (F541).
    pub playback: SelectView,
}

pub(super) fn view(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
    channel: &ChannelInfo,
) -> ChannelSettingsView {
    let lang = model.lang();
    let (kind, voice) = match channel.kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        } => {
            let voice = VoiceSettingsView {
                bitrate: bitrate_select(model, channel.id, bitrate),
                share: share_right(model, channel.id, share),
                webcam: video_admin::channel_webcam(model, channel.id, webcam),
                playback: playback_admin::channel_right(model, channel.id, playback),
            };
            (AdminLabel::VoiceChannel, Some(voice))
        }
        ChannelKind::Text => (AdminLabel::TextChannel, None),
    };
    let category = channels::category_name(state, channel.category_id, lang);
    let (keep_files, keep_messages) = storage::durations(model, panel, channel);
    ChannelSettingsView {
        id: channel.id,
        name: channel.name.to_string(),
        place: format!("{} · {category}", kind.text(lang)),
        category: category_of(model, state, channel),
        audience: audience(model, channel),
        files: files(model, channel),
        history: history(model, channel),
        formatting: formatting(model, channel),
        keep_files,
        keep_messages,
        keep_hint: StorageLabel::NoCleanupHint.text(lang).to_owned(),
        removal: storage::retention_removal(panel, state, channel.id, lang),
        voice,
    }
}

/// Category of a channel, or "No category" (F13).
fn category_of(model: &AppModel, state: &ServerState, channel: &ChannelInfo) -> SelectView {
    let id = channel.id;
    channels::category_select(
        model,
        SelectId::new(format!("channel-category-{id}")),
        channel.category_id,
        state,
        |choice| AdminChannelIntent::MoveToCategory(id, choice),
    )
}

/// Bitrate of a voice channel (F26).
fn bitrate_select(model: &AppModel, id: ChannelId, current: Bitrate) -> SelectView {
    let steps = (MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).step_by(BITRATE_STEP);
    model.select(
        SelectId::new(format!("channel-bitrate-{id}")),
        AdminLabel::BitrateTitle.text(model.lang()),
        &current,
        offered(steps, current.kbps()).filter_map(|kbps| Bitrate::from_kbps(kbps).ok()),
        |value| format!("{} kbit/s", value.kbps()),
        |value| {
            Intent::Admin(AdminIntent::Channels(
                AdminChannelIntent::SetChannelBitrate(id, value),
            ))
        },
    )
}

/// History of a channel (F57).
fn history(model: &AppModel, channel: &ChannelInfo) -> SelectView {
    let lang = model.lang();
    let id = channel.id;
    model.select(
        SelectId::new(format!("channel-history-{id}")),
        AdminLabel::HistoryTitle.text(lang),
        &channel.history,
        [HistoryMode::SinceJoin, HistoryMode::Full],
        |value| AdminLabel::HistoryMode(*value).text(lang).to_owned(),
        |value| {
            Intent::Admin(AdminIntent::Channels(
                AdminChannelIntent::SetChannelHistory(id, value),
            ))
        },
    )
}

/// Access to a channel (F73).
fn audience(model: &AppModel, channel: &ChannelInfo) -> SelectView {
    let lang = model.lang();
    let id = channel.id;
    model.select(
        SelectId::new(format!("channel-audience-{id}")),
        AdminLabel::AudienceTitle.text(lang),
        &channel.audience,
        [ChannelAudience::Everyone, ChannelAudience::Admins],
        |value| AdminLabel::ChannelAudience(*value).text(lang).to_owned(),
        |value| {
            Intent::Admin(AdminIntent::Channels(
                AdminChannelIntent::SetChannelAudience(id, value),
            ))
        },
    )
}

/// Chat formatting of a channel, text or voice (F199).
fn formatting(model: &AppModel, channel: &ChannelInfo) -> SelectView {
    let lang = model.lang();
    let id = channel.id;
    model.select(
        SelectId::new(format!("channel-formatting-{id}")),
        AdminLabel::FormattingTitle.text(lang),
        &channel.formatting,
        [ChannelFormatting::Enabled, ChannelFormatting::Disabled],
        |value| FormattingLabel::Setting(*value).text(lang).to_owned(),
        |value| {
            Intent::Admin(AdminIntent::Channels(
                AdminChannelIntent::SetChannelFormatting(id, value),
            ))
        },
    )
}

/// Who may send files in a channel (F236).
fn files(model: &AppModel, channel: &ChannelInfo) -> SelectView {
    let lang = model.lang();
    let id = channel.id;
    model.select(
        SelectId::new(format!("channel-files-{id}")),
        AdminLabel::FilesTitle.text(lang),
        &channel.files,
        [FilePolicy::Everyone, FilePolicy::Admins, FilePolicy::Nobody],
        |value| TransferLabel::Policy(*value).text(lang).to_owned(),
        |value| {
            Intent::Admin(AdminIntent::Channels(AdminChannelIntent::SetChannelFiles(
                id, value,
            )))
        },
    )
}

/// Right to share the screen of a voice channel (F119).
fn share_right(model: &AppModel, id: ChannelId, current: SharePolicy) -> SelectView {
    let lang = model.lang();
    model.select(
        SelectId::new(format!("channel-share-{id}")),
        AdminLabel::ShareRight.text(lang),
        &current,
        POLICIES,
        |value| AdminLabel::SharePolicy(*value).text(lang).to_owned(),
        |value| {
            Intent::Admin(AdminIntent::Channels(AdminChannelIntent::SetChannelShare(
                id, value,
            )))
        },
    )
}
