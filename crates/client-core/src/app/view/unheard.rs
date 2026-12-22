//! "Nobody hears you" on screen: the microphone button that blinks with its
//! text (F445) and the boxes of the "Audio and microphone" tab (F446).

use super::super::intent::{Intent, UnheardIntent};
use super::super::model::AppModel;
use super::SettingToggleView;
use crate::audio::Toggle;
use crate::i18n::{AudioLabel, VoiceLabel};

/// Alert shown on the microphone button (F445).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnheardView {
    /// "On ne vous entend pas", next to the button.
    pub text: String,
    /// The blinking button is lit right now.
    pub lit: bool,
}

/// The two boxes of the alert (F446).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnheardSettingsView {
    /// "Closed microphone alert".
    pub alert: SettingToggleView,
    /// "Also with push-to-talk", greyed while there is no alert at all.
    pub push_to_talk: SettingToggleView,
}

/// The alert, while it is shown.
pub(super) fn alert(model: &AppModel) -> Option<UnheardView> {
    model.unheard_lit().map(|lit| UnheardView {
        text: VoiceLabel::Unheard.text(model.lang()).to_owned(),
        lit,
    })
}

/// The boxes of the settings.
pub(super) fn settings(model: &AppModel) -> UnheardSettingsView {
    let prefs = &model.prefs.unheard;
    let row = |label: AudioLabel, toggle, enabled, intent| SettingToggleView {
        label: label.text(model.lang()).to_owned(),
        on: toggle == Toggle::On,
        enabled,
        note: None,
        intent: Intent::Unheard(intent),
    };
    UnheardSettingsView {
        alert: row(
            AudioLabel::UnheardAlert,
            prefs.alert,
            true,
            UnheardIntent::ToggleAlert,
        ),
        push_to_talk: row(
            AudioLabel::UnheardPushToTalk,
            prefs.push_to_talk,
            prefs.alert == Toggle::On,
            UnheardIntent::TogglePushToTalk,
        ),
    }
}
