//! Groups, member picker, "typing…" and "seen", in English.

use crate::i18n::groups::{GroupLabel, GroupText};

pub(crate) fn label(label: GroupLabel) -> &'static str {
    match label {
        GroupLabel::NewConversation => "New conversation",
        GroupLabel::AddTitle => "Add to the group",
        GroupLabel::NotEncrypted => {
            "Direct messages are not end-to-end encrypted: whoever hosts the server can read them on their disk."
        }
        GroupLabel::SearchPlaceholder => "Search a member",
        GroupLabel::NoMatch => "No member found.",
        GroupLabel::Searching => "Searching…",
        GroupLabel::NobodyOnline => "Nobody else is online: search a nickname.",
        GroupLabel::GroupFull => "A group has 10 participants at most.",
        GroupLabel::Write => "Write",
        GroupLabel::CreateGroup => "Create the group",
        GroupLabel::Add => "Add",
        GroupLabel::RemoveFromGroup => "Remove from the group",
        GroupLabel::Remove => "Remove",
        GroupLabel::Rename => "Rename",
        GroupLabel::NameTitle => "Group name",
        GroupLabel::NamePlaceholder => "No name",
        GroupLabel::NameInvalid => "The name fits on one line, without special characters.",
        GroupLabel::Leave => "Leave the group",
        GroupLabel::LeaveQuestion => "Leave this group?",
        GroupLabel::LeaveConfirm => "Leave",
        GroupLabel::Seen => "Seen",
        GroupLabel::ManagerOnly => "Only the group's manager can do this.",
    }
}

pub(crate) fn text(text: &GroupText) -> String {
    match text {
        GroupText::Joined(nickname) => format!("{nickname} joined the group."),
        GroupText::Left(nickname) => format!("{nickname} left the group."),
        GroupText::Removed(nickname) => format!("{nickname} was removed from the group."),
        GroupText::Renamed(name) => format!("The group is now called {name}."),
        GroupText::RemoveQuestion(nickname) => format!("Remove {nickname} from the group?"),
        GroupText::AuthorPrefix(nickname) => format!("{nickname}: "),
        GroupText::Typing(writers) => match writers.as_slice() {
            [one] => format!("{one} is typing…"),
            [first, second] => format!("{first} and {second} are typing…"),
            _ => "Several people are typing…".to_owned(),
        },
        GroupText::SeenBy(readers, more) => {
            let names = readers.join(", ");
            match more {
                0 => format!("Seen by {names}"),
                1 => format!("Seen by {names} and 1 other"),
                more => format!("Seen by {names} and {more} others"),
            }
        }
    }
}
