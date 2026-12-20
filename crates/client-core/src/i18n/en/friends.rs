//! "Amis en ligne", in English.

use crate::i18n::friends::{FriendsLabel, FriendsText};

pub(crate) fn label(label: FriendsLabel) -> &'static str {
    match label {
        FriendsLabel::Title => "Friends online",
    }
}

pub(crate) fn text(text: &FriendsText) -> String {
    match text {
        FriendsText::InVoice(room) => format!("in voice in {room}"),
        FriendsText::SeeAll(count) => format!("See all ({count})"),
    }
}
