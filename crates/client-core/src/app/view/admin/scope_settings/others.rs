//! « Autres réglages » (F612): history, formatting, how long files and messages
//! are kept and bitrate, each in a dropdown (F485) that applies what is chosen.

use std::collections::BTreeSet;

use disvoice_protocol::{
    Bitrate, ChannelFormatting, HistoryMode, MAX_BITRATE_KBPS, MIN_BITRATE_KBPS, Retention,
    ScopeSettings, Setting, SettingKey, SettingState, SettingValue,
};

use super::{OriginView, Page, act, is_own};
use crate::app::intent::{AdminChannelIntent, SelectId};
use crate::app::view::{SelectOptionView, SelectView};
use crate::i18n::{AdminLabel, FormattingLabel, StorageLabel};

/// Step between the bitrates offered, in kbit/s (F26).
const BITRATE_STEP: usize = 16;

/// The durations offered (F258), in display order.
const RETENTIONS: [Retention; 5] = [
    Retention::Forever,
    Retention::Days7,
    Retention::Days30,
    Retention::Days90,
    Retention::Days365,
];

/// The settings that are not lists of roles, in the order shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherSettingsView {
    /// History: whole or since the arrival (F57).
    pub history: FollowedSelectView,
    /// Chat formatting: enabled or disabled (F199).
    pub formatting: FollowedSelectView,
    /// How long the files stay (F258).
    pub keep_files: FollowedSelectView,
    /// How long the messages stay (F258).
    pub keep_messages: FollowedSelectView,
    /// "Forever" for both means no automatic cleanup (F270).
    pub keep_hint: String,
    /// Bitrate (F26), which a text channel does not have.
    pub bitrate: Option<FollowedSelectView>,
}

/// A dropdown whose first choice is what is above.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedSelectView {
    /// The dropdown.
    pub select: SelectView,
    /// Where its value comes from.
    pub origin: OriginView,
    /// The channels that do not follow it.
    pub except: Option<String>,
}

/// How many of them are its own.
pub(super) fn own(settings: &ScopeSettings) -> usize {
    let own = [
        is_own(&settings.history),
        is_own(&settings.formatting),
        is_own(&settings.keep_files),
        is_own(&settings.keep_messages),
        settings.bitrate.as_ref().is_some_and(is_own),
    ];
    own.into_iter().filter(|own| *own).count()
}

/// The bitrates offered, and `current` at its place when it is none of them: a
/// value set elsewhere stays shown and ticked.
fn bitrates(current: Bitrate) -> impl Iterator<Item = Bitrate> {
    let steps = (MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).step_by(BITRATE_STEP);
    let all: BTreeSet<u32> = steps.chain([current.kbps()]).collect();
    all.into_iter()
        .filter_map(|kbps| Bitrate::from_kbps(kbps).ok())
}

impl Page<'_> {
    pub(super) fn others(&self, settings: &ScopeSettings) -> OtherSettingsView {
        let lang = self.lang;
        let kept = |value: &Retention| StorageLabel::Retention(*value).text(lang).to_owned();
        OtherSettingsView {
            history: self.select(
                (SettingKey::History, AdminLabel::HistoryTitle.text(lang)),
                &settings.history,
                [HistoryMode::SinceJoin, HistoryMode::Full],
                |value| AdminLabel::HistoryMode(*value).text(lang).to_owned(),
                |history| SettingValue::History { history },
            ),
            formatting: self.select(
                (
                    SettingKey::Formatting,
                    AdminLabel::FormattingTitle.text(lang),
                ),
                &settings.formatting,
                [ChannelFormatting::Enabled, ChannelFormatting::Disabled],
                |value| FormattingLabel::Setting(*value).text(lang).to_owned(),
                |formatting| SettingValue::Formatting { formatting },
            ),
            keep_files: self.select(
                (SettingKey::KeepFiles, StorageLabel::KeepFiles.text(lang)),
                &settings.keep_files,
                RETENTIONS,
                kept,
                |keep_files| SettingValue::KeepFiles { keep_files },
            ),
            keep_messages: self.select(
                (
                    SettingKey::KeepMessages,
                    StorageLabel::KeepMessages.text(lang),
                ),
                &settings.keep_messages,
                RETENTIONS,
                kept,
                |keep_messages| SettingValue::KeepMessages { keep_messages },
            ),
            keep_hint: StorageLabel::NoCleanupHint.text(lang).to_owned(),
            bitrate: settings.bitrate.as_ref().map(|bitrate| {
                self.select(
                    (SettingKey::Bitrate, AdminLabel::BitrateTitle.text(lang)),
                    bitrate,
                    bitrates(*bitrate.state.value()),
                    |value| format!("{} kbit/s", value.kbps()),
                    |bitrate| SettingValue::Bitrate { bitrate },
                )
            }),
        }
    }

    /// A setting: what is above, then its values. Followed, none of them is
    /// ticked: choosing the same one makes it its own.
    fn select<T: PartialEq>(
        &self,
        (key, title): (SettingKey, &str),
        setting: &Setting<T>,
        values: impl IntoIterator<Item = T>,
        name: impl Fn(&T) -> String,
        value: impl Fn(T) -> SettingValue,
    ) -> FollowedSelectView {
        let state = &setting.state;
        let own = match state {
            SettingState::Own { value, .. } => Some(value),
            SettingState::Followed(_) => None,
        };
        let first = self.followed(state, &name).map(|label| {
            let reset = act(AdminChannelIntent::Reset(self.scope, key));
            SelectOptionView::new(label, own.is_none(), Ok(reset))
        });
        let values = values.into_iter().map(|choice| {
            let (label, chosen) = (name(&choice), own == Some(&choice));
            let set = AdminChannelIntent::Set(self.scope, value(choice));
            SelectOptionView::new(label, chosen, Ok(act(set)))
        });
        FollowedSelectView {
            select: self.model.select_among(
                SelectId::new(format!("setting-{key:?}-{:?}", self.scope)),
                title.to_owned(),
                name(state.value()),
                first.into_iter().chain(values).collect(),
            ),
            origin: self.origin(key, state),
            except: self.except(setting.exceptions),
        }
    }
}
