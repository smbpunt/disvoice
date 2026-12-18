//! Profile, in English.

use crate::i18n::profile::ProfileText;

pub(crate) fn text(text: &ProfileText) -> String {
    match text {
        ProfileText::NicknameNow { server, nickname } => {
            format!("Your nickname on {server} is now {nickname}.")
        }
        ProfileText::NicknameTaken => "This nickname is already taken on this server.".to_owned(),
        ProfileText::NicknameFailed(reason) => format!("Nickname not changed: {reason}"),
    }
}
