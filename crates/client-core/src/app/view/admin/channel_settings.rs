//! Settings of a channel in the administration menu (F583), each in a
//! dropdown (F485), with the value the server last told.

use std::collections::BTreeSet;

use disvoice_protocol::{
    Bitrate, ChannelFormatting, ChannelId, ChannelInfo, ChannelKind, HistoryMode, MAX_BITRATE_KBPS,
    MIN_BITRATE_KBPS, Retention,
};

use super::super::super::intent::{AdminChannelIntent, AdminIntent, Intent, SelectId};
use super::super::super::model::AppModel;
use super::super::SelectView;
use super::channels;
use crate::i18n::{AdminLabel, FormattingLabel, StorageLabel};
use crate::state::ServerState;

/// Step between the bitrates offered for a voice channel, in kbit/s (F26).
const BITRATE_STEP: usize = 16;

/// The durations offered (F258), in display order.
const RETENTIONS: [Retention; 5] = [
    Retention::Forever,
    Retention::Days7,
    Retention::Days30,
    Retention::Days90,
    Retention::Days365,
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
    /// Bitrate (F26), which only a voice channel has.
    pub bitrate: Option<SelectView>,
}

pub(super) fn view(
    model: &AppModel,
    state: &ServerState,
    channel: &ChannelInfo,
) -> ChannelSettingsView {
    let lang = model.lang();
    let (kind, bitrate) = match channel.kind {
        ChannelKind::Voice { bitrate } => (
            AdminLabel::VoiceChannel,
            Some(bitrate_select(model, channel.id, bitrate)),
        ),
        ChannelKind::Text => (AdminLabel::TextChannel, None),
    };
    let category = channels::category_name(state, channel.category_id, lang);
    ChannelSettingsView {
        id: channel.id,
        name: channel.name.to_string(),
        place: format!("{} · {category}", kind.text(lang)),
        history: history(model, channel),
        formatting: formatting(model, channel),
        keep_files: keep(
            model,
            (channel.id, "files", StorageLabel::KeepFiles),
            channel.keep_files,
            AdminChannelIntent::KeepChannelFiles,
        ),
        keep_messages: keep(
            model,
            (channel.id, "messages", StorageLabel::KeepMessages),
            channel.keep_messages,
            AdminChannelIntent::KeepChannelMessages,
        ),
        keep_hint: StorageLabel::NoCleanupHint.text(lang).to_owned(),
        bitrate,
    }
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

/// How long a channel keeps its files, or its messages (F258), as the server
/// has it: a choice that waits for an agreement is not shown as done.
fn keep(
    model: &AppModel,
    (id, what, title): (ChannelId, &str, StorageLabel),
    current: Retention,
    choose: fn(ChannelId, Retention) -> AdminChannelIntent,
) -> SelectView {
    let lang = model.lang();
    model.select(
        SelectId::new(format!("channel-keep-{what}-{id}")),
        title.text(lang),
        &current,
        RETENTIONS,
        |value| StorageLabel::Retention(*value).text(lang).to_owned(),
        |value| Intent::Admin(AdminIntent::Channels(choose(id, value))),
    )
}
