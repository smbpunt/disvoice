//! Watching the video of a voice channel, in English.

use crate::i18n::watch::WatchLabel;

pub(crate) fn label(label: WatchLabel) -> &'static str {
    match label {
        WatchLabel::Watch => "Watch",
        WatchLabel::Stop => "Stop watching",
        WatchLabel::Rejoin => "Join again",
        WatchLabel::Resynchronize => "Synchronize again",
        WatchLabel::Retry => "Try again",
        WatchLabel::HeadsetAdvised => {
            "Headset advised: without one, your microphone may send the sound of the video back."
        }
        WatchLabel::JoinFirst => "The voice link is not established.",
        WatchLabel::Loading => "Loading…",
        WatchLabel::Covered => "Paused for you as long as something is open over it.",
        WatchLabel::NeedsClick => "Click in the video to start it.",
        WatchLabel::Alone => "Paused for you only.",
        WatchLabel::Behind => "The video cannot keep up with the others.",
        WatchLabel::Refused => "YouTube does not allow this video to be played here.",
        WatchLabel::Broken => "The video does not work for you. The others still see it.",
        WatchLabel::NoRoom => {
            "Not enough room: make the window larger or open the video in its own window."
        }
        WatchLabel::NoRoomApart => "Not enough room: make the window larger.",
        WatchLabel::OpenApart => "Open in its own window",
        WatchLabel::ShownApart => "The video is open in its own window.",
        WatchLabel::ShownFullscreen => "The video is in full screen.",
        WatchLabel::PausedOutside => "Video paused for you.",
        WatchLabel::ComponentMissing => {
            "The web component of the system is missing. Install it, then restart Disvoice."
        }
        WatchLabel::ComponentNotStarting => {
            "The web component of the system does not start. Update it, then restart Disvoice."
        }
        WatchLabel::ComponentHelp => "Help",
        WatchLabel::AgreementTitle => "Watch YouTube videos?",
        WatchLabel::AgreementAddress => {
            "The video opens in the player of YouTube, on your computer. YouTube will see your \
             IP address."
        }
        WatchLabel::AgreementCookies => "YouTube may set cookies.",
        WatchLabel::AgreementKept => {
            "Your agreement is kept on this computer. You can take it back in the settings, \
             Appearance tab."
        }
        WatchLabel::PrivacyPage => "What YouTube learns and what Disvoice keeps",
        WatchLabel::YoutubeTerms => "YouTube terms of service",
        WatchLabel::GooglePrivacy => "Google privacy policy",
        WatchLabel::Agree => "Agree and watch",
        WatchLabel::SettingsTitle => "YouTube videos",
        WatchLabel::SettingsGiven => {
            "You agreed that the player contacts YouTube when you watch a video."
        }
        WatchLabel::SettingsNotGiven => {
            "Your agreement will be asked at the first \"Watch\". Until then, nothing contacts YouTube."
        }
        WatchLabel::Withdraw => "Take back my agreement",
    }
}
