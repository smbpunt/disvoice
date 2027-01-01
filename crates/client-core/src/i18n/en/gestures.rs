//! Pencil and two presses, in English.

use crate::i18n::gestures::GestureLabel;

pub(crate) fn label(label: GestureLabel) -> &'static str {
    match label {
        GestureLabel::NameGone => "What you were renaming no longer exists: nothing was saved.",
        GestureLabel::NameRefused => "You can no longer change this nickname: nothing was saved.",
        GestureLabel::GroupNameRefused => {
            "You can no longer change the name of this group: nothing was saved."
        }
        GestureLabel::NameUnsaved => "Server unreachable: the new name was not saved.",
        GestureLabel::DeleteQuestion => "Delete?",
        GestureLabel::RemoveQuestion => "Remove?",
        GestureLabel::ClearQuestion => "Empty?",
        GestureLabel::StopQuestion => "Stop everything?",
        GestureLabel::KickQuestion => "Kick?",
        GestureLabel::MakePublicQuestion => "Make public?",
        GestureLabel::MakePublicHint => "The server password will be erased",
    }
}
