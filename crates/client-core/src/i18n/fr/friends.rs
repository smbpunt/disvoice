//! « Amis en ligne », en français (F372 à F375, mot pour mot).

use crate::i18n::friends::{FriendsLabel, FriendsText};

pub(crate) fn label(label: FriendsLabel) -> &'static str {
    match label {
        FriendsLabel::Title => "Amis en ligne",
    }
}

pub(crate) fn text(text: &FriendsText) -> String {
    match text {
        FriendsText::InVoice(room) => format!("en vocal dans {room}"),
        FriendsText::SeeAll(count) => format!("Voir tout ({count})"),
    }
}
