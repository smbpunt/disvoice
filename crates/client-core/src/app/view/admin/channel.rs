//! A channel in the administration menu: its settings, each in a dropdown
//! (F485), with the value the server last told.

use std::collections::BTreeSet;

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelFormatting, ChannelId, ChannelInfo, ChannelKind, FilePolicy,
    HistoryMode, MAX_BITRATE_KBPS, MIN_BITRATE_KBPS, SharePolicy,
};

use super::super::super::intent::{
    AdminChannelIntent, AdminIntent, AdminTarget, Intent, SelectId, Step,
};
use super::super::super::model::AppModel;
use super::super::super::panels::admin::moved;
use super::super::{SelectView, channels, playback_admin, storage, video_admin};
use super::AdminChannelView;
use crate::i18n::{AdminLabel, FormattingLabel, TransferLabel};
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

pub(super) fn channel_view(
    model: &AppModel,
    state: &ServerState,
    channel: &ChannelInfo,
    renaming: Option<AdminTarget>,
) -> AdminChannelView {
    let siblings: Vec<_> = state
        .channels()
        .iter()
        .filter(|other| other.category_id == channel.category_id)
        .map(|other| other.id)
        .collect();
    let index = siblings
        .iter()
        .position(|id| *id == channel.id)
        .unwrap_or_default();
    let (bitrate, share, webcam, playback) = match channel.kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        } => (Some(bitrate), Some(share), Some(webcam), Some(playback)),
        ChannelKind::Text => (None, None, None, None),
    };
    AdminChannelView {
        id: channel.id,
        name: channel.name.to_string(),
        kind: channels::kind(&channel.kind),
        category: category(model, state, channel),
        bitrate: bitrate.map(|bitrate| bitrate_select(model, channel.id, bitrate)),
        history: history(model, channel),
        audience: audience(model, channel),
        formatting: formatting(model, channel),
        files: files(model, channel),
        share: share.map(|share| share_right(model, channel.id, share)),
        webcam: webcam.map(|right| video_admin::channel_webcam(model, channel.id, right)),
        playback: playback.map(|right| playback_admin::channel_right(model, channel.id, right)),
        retention: storage::retention_setting(channel, model.lang()),
        renaming: renaming == Some(AdminTarget::Channel(channel.id)),
        can_up: moved(index, siblings.len(), Step::Down).is_some(),
        can_down: moved(index, siblings.len(), Step::Up).is_some(),
    }
}

/// Category of a channel, or "No category" (F13).
fn category(model: &AppModel, state: &ServerState, channel: &ChannelInfo) -> SelectView {
    let lang = model.lang();
    let id = channel.id;
    let categories = state.categories();
    let current = channel
        .category_id
        .filter(|id| categories.iter().any(|category| category.id == *id));
    model.select(
        SelectId::new(format!("channel-category-{id}")),
        AdminLabel::CategoryTitle.text(lang),
        &current,
        std::iter::once(None).chain(categories.iter().map(|category| Some(category.id))),
        |choice| {
            categories
                .iter()
                .find(|category| Some(category.id) == *choice)
                .map_or_else(
                    || AdminLabel::NoCategory.text(lang).to_owned(),
                    |category| category.name.to_string(),
                )
        },
        |choice| {
            Intent::Admin(AdminIntent::Channels(AdminChannelIntent::MoveToCategory(
                id, choice,
            )))
        },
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
