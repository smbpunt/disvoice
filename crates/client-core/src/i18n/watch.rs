//! Watching the video of a voice channel (F530 to F538): "Watch", the player's
//! place, the agreement and the settings.

use super::{Lang, en, fr};

/// Fixed text of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchLabel {
    /// Button: opens the videos of the queue here (F530).
    Watch,
    /// Button: closes them.
    Stop,
    /// Button: back with the others, after a pause for oneself (F534).
    Rejoin,
    /// Button: tries again once the player gave up (F534).
    Resynchronize,
    /// Button: tries again after a breakdown.
    Retry,
    /// Tooltip of "Watch".
    HeadsetAdvised,
    /// The voice link is not established.
    JoinFirst,
    /// The player opens.
    Loading,
    /// The player is off the screen, a menu or a window being over the call.
    Covered,
    /// The system wants a click in the player.
    NeedsClick,
    /// Paused by the person, for them alone.
    Alone,
    /// It does not keep up with the others.
    Behind,
    /// YouTube refuses the video here (F536).
    Refused,
    /// The player broke down, here only.
    Broken,
    /// Less than 200 × 200 points in the call view (F532).
    NoRoom,
    /// Same, in a window of its own.
    NoRoomApart,
    /// Button: the video in a window of its own (F535).
    OpenApart,
    /// Said in the call while the video is in its window.
    ShownApart,
    /// Said in the call while it fills a screen.
    ShownFullscreen,
    /// Reminder outside the call view.
    PausedOutside,
    /// No web component on this computer (F538).
    ComponentMissing,
    /// It is there and does not start (F538).
    ComponentNotStarting,
    /// Link of the two above.
    ComponentHelp,
    /// Title of the agreement (F531).
    AgreementTitle,
    /// What YouTube sees.
    AgreementAddress,
    /// What YouTube may keep.
    AgreementCookies,
    /// How to take it back.
    AgreementKept,
    /// Link to our page.
    PrivacyPage,
    /// Link to the terms of YouTube.
    YoutubeTerms,
    /// Link to the policy of Google.
    GooglePrivacy,
    /// Button: yes.
    Agree,
    /// Title in the settings.
    SettingsTitle,
    /// The agreement is given.
    SettingsGiven,
    /// It is not.
    SettingsNotGiven,
    /// Button that takes it back.
    Withdraw,
}

impl WatchLabel {
    /// Text in this language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::watch::label(self),
            Lang::En => en::watch::label(self),
        }
    }
}
