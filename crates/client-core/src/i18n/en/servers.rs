//! Serveurs, en anglais.

use disvoice_protocol::Role;

use crate::app::ServerMenuItem;
use crate::i18n::servers::{DialogLabel, HomeLabel, ServersLabel, ServersText};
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
        ServersLabel::Home => "Home",
        ServersLabel::YourServers => "Your servers",
        ServersLabel::AddServer => "Add a server",
        ServersLabel::Retry => "Retry",
        ServersLabel::RemoveThisServer => "Remove this server",
        ServersLabel::ServerMenu => "Server menu",
    }
}

pub(crate) fn home(label: HomeLabel) -> &'static str {
    match label {
        HomeLabel::NoServer => "No servers",
        HomeLabel::NoServerHint => "Add a server to get started.",
        HomeLabel::ToRead => "Unread",
        HomeLabel::AllRead => "All caught up",
        HomeLabel::ActiveServers => "Active servers",
        HomeLabel::UnreadMessages => "Unread messages",
        HomeLabel::EveryoneMentions => "@tous mentions",
        HomeLabel::PersonalMentions => "Personal mentions",
        HomeLabel::MostActive => "Most active servers",
    }
}

pub(crate) fn dialog(label: DialogLabel) -> &'static str {
    match label {
        DialogLabel::Connecting => "Connecting…",
        DialogLabel::Add => "Add",
        DialogLabel::Host => "Host",
        DialogLabel::Port => "Port",
        DialogLabel::Nickname => "Nickname",
        DialogLabel::OptionalPassword => "Server password (if needed)",
        DialogLabel::InviteServer => "Server from the invite link",
        DialogLabel::InviteFingerprint => "Fingerprint from the invite link",
        DialogLabel::CertificateChanged => "Warning: the server's certificate has changed",
        DialogLabel::StoredFingerprint => "Stored fingerprint",
        DialogLabel::PresentedFingerprint => "Presented fingerprint",
        DialogLabel::Reject => "Reject",
        DialogLabel::TrustCertificate => "Trust the new certificate",
        DialogLabel::InviteMismatch => "Warning: the invite link does not match",
        DialogLabel::LinkFingerprint => "Fingerprint from the link",
        DialogLabel::KeepFingerprint => "Keep the stored fingerprint",
        DialogLabel::PasswordTitle => "Server password",
        DialogLabel::Password => "Password",
        DialogLabel::Later => "Later",
        DialogLabel::SignIn => "Connect",
        DialogLabel::RemoveServerTitle => "Remove the server",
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
        ServersText::CertificateChanged(address) => format!(
            "The certificate presented by {address} is not the one stored at the first \
             connection. The server may have been reinstalled, or someone may be impersonating \
             it. Check the fingerprint with the server's admin (it is shown in its logs) before \
             trusting it."
        ),
        ServersText::InviteMismatch(address) => format!(
            "The invite link for {address} carries a different fingerprint from the one stored \
             for this server. The link may be old, or forged. The stored fingerprint is kept; \
             check with the server's admin."
        ),
    }
}
