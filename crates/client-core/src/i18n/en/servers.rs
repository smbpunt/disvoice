//! Serveurs, en anglais.

use disvoice_protocol::Role;

use crate::app::ServerMenuItem;
use crate::i18n::servers::{ServersLabel, ServersText};
use crate::i18n::{ConnectionText, ErrorText, Lang};

pub(crate) fn label(label: ServersLabel) -> &'static str {
    match label {
        ServersLabel::HostMissing => "Enter the server host",
        ServersLabel::HostInvalid => "Invalid host",
        ServersLabel::PortInvalid => "Invalid port (1 to 65535)",
        ServersLabel::NicknameInvalid => "The nickname must be 2 to 32 characters, on one line",
        ServersLabel::PasswordInvalid => "Invalid password (128 characters at most, on one line)",
        ServersLabel::PasswordMissing => "Enter the server password",
        ServersLabel::AlreadyListed => "This server is already in the list",
        ServersLabel::CertificateRefused => "Certificate refused: the server was not added",
        ServersLabel::InviteIgnored => {
            "Invite link ignored: finish what is open first, then open the link again."
        }
        ServersLabel::InviteCopied => {
            "Invite link copied. It contains neither a password nor a nickname."
        }
        ServersLabel::Role(Role::Admin) => "admin",
        ServersLabel::Role(Role::Member) => "member",
        ServersLabel::MenuItem(ServerMenuItem::CopyInvite) => "Copy invite link",
        ServersLabel::MenuItem(ServerMenuItem::Administration) => "Administration",
        ServersLabel::MenuItem(ServerMenuItem::AdminToken) => "Admin token",
    }
}

pub(crate) fn text(text: &ServersText) -> String {
    match text {
        ServersText::InviteInvalid(error) => format!(
            "Invalid invite link: {}",
            ErrorText::Invite(*error).text(Lang::En)
        ),
        ServersText::ConnectFailed(cause) => format!(
            "Cannot connect: {}",
            ConnectionText::Retry(*cause).text(Lang::En)
        ),
        ServersText::Unreachable(1) => "1 server unreachable".to_owned(),
        ServersText::Unreachable(count) => format!("{count} servers unreachable"),
        ServersText::InVoice(count) => format!("{count} in voice"),
        ServersText::ConfirmRemoval(name) => format!(
            "Remove “{name}” from the list? You can add it again later, with the same nickname."
        ),
    }
}
