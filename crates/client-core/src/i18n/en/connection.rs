//! Connexions et refus du serveur, en anglais.

use disvoice_protocol::{BanExpiry, ErrorCode};

use crate::app::TimeZoneChoice;
use crate::i18n::connection::ConnectionText;
use crate::i18n::{CommonLabel, Lang, VersionText};
use crate::servers::{
    ConnectionStatus, Outdated, RequestError, RetryCause, StopReason, UnusableAddress,
};

/// Pseudo refusé (F04).
const NICKNAME_TAKEN: &str = "This nickname belongs to another identity on this server";

pub(crate) fn text(text: &ConnectionText) -> String {
    match text {
        ConnectionText::Status(status, zone) => status_text(status, *zone),
        ConnectionText::Stopped(reason, zone) => stop_reason(reason, *zone),
        ConnectionText::Retry(cause) => retry_cause(*cause).to_owned(),
        ConnectionText::Refusal(code, zone) => refusal(code, *zone),
        ConnectionText::Request(error, zone) => request_error(error, *zone),
    }
}

fn status_text(status: &ConnectionStatus, zone: TimeZoneChoice) -> String {
    match status {
        ConnectionStatus::Connecting => "Connecting…".to_owned(),
        ConnectionStatus::Connected => "Connected".to_owned(),
        ConnectionStatus::Reconnecting {
            attempt,
            retry_in,
            cause,
        } => format!(
            "Reconnecting ({}): attempt {attempt} in {} s",
            retry_cause(*cause),
            retry_in.as_secs().max(1)
        ),
        ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::NicknameTaken)) => format!(
            "{NICKNAME_TAKEN}: if you imported an identity, remove this server, then add it \
             again with that identity's nickname"
        ),
        ConnectionStatus::Stopped(reason) => stop_reason(reason, zone),
    }
}

fn retry_cause(cause: RetryCause) -> &'static str {
    match cause {
        RetryCause::Lost => "server unreachable",
        RetryCause::ServerShutdown => "server stopped",
        RetryCause::ServerFull => "server full",
        RetryCause::ServerBusy => "the server is not responding",
        RetryCause::RateLimited => "too many attempts, the server is asking you to wait",
    }
}

fn stop_reason(reason: &StopReason, zone: TimeZoneChoice) -> String {
    match reason {
        StopReason::Removed => "Disconnected".to_owned(),
        StopReason::Kicked => "Kicked by a moderator".to_owned(),
        StopReason::Banned(expiry) => banned(*expiry, zone),
        StopReason::SessionReplaced => {
            "Disconnected: your identity signed in somewhere else".to_owned()
        }
        StopReason::Refused(code) => refusal(code, zone),
        StopReason::CertificateChanged { .. } => {
            "Connection blocked: the server's certificate has changed".to_owned()
        }
        StopReason::UnsupportedVersion {
            outdated: Outdated::Client,
            ..
        } => VersionText::ClientOutdated.text(Lang::En).to_owned(),
        StopReason::UnsupportedVersion {
            outdated: Outdated::Server,
            ..
        } => VersionText::ServerOutdated.text(Lang::En).to_owned(),
        StopReason::UnknownCause => VersionText::UnknownDisconnection.text(Lang::En).to_owned(),
        StopReason::Unusable(why) => format!("Unusable address: {}", unusable(why)),
    }
}

fn refusal(code: &ErrorCode, zone: TimeZoneChoice) -> String {
    let text = match code {
        ErrorCode::WrongPassword => "Wrong server password",
        ErrorCode::PasswordRequired => "This server is password-protected. Please enter it.",
        ErrorCode::NicknameTaken => NICKNAME_TAKEN,
        ErrorCode::Banned { expiry } => return banned(*expiry, zone),
        ErrorCode::ServerFull => "The server is full",
        ErrorCode::TooManyAttempts { retry_after_secs } => {
            return format!("Too many attempts: try again in {retry_after_secs} s");
        }
        // The server refuses a client too old for it.
        ErrorCode::UnsupportedVersion { .. } => VersionText::ClientOutdated.text(Lang::En),
        ErrorCode::UnsupportedRequest => VersionText::UnknownRequest.text(Lang::En),
        ErrorCode::Unknown => VersionText::UnknownRefusal.text(Lang::En),
        ErrorCode::AuthenticationFailed => "Identity refused by the server",
        ErrorCode::Forbidden => "You do not have this right",
        ErrorCode::NotFound => "Not found (deleted in the meantime?)",
        ErrorCode::InvalidState => "Not possible right now",
        ErrorCode::RoleCycle => "Not possible: that role already has the rights of this one",
        ErrorCode::ConfirmationRequired { .. } => {
            "Nothing changed: this change must be confirmed first"
        }
        ErrorCode::ChannelWouldOpen => {
            "Not possible: roles that do not see this channel would see it. Only an admin can do that."
        }
        ErrorCode::HoldsHiddenChannel => {
            "Not possible: this category holds a channel that you do not see"
        }
        ErrorCode::ChannelWouldBeHidden => {
            "Not possible: you would not see the channel created here"
        }
        ErrorCode::HandshakeTimeout => "The server did not get an answer in time",
        ErrorCode::Internal => "Internal server error",
        ErrorCode::InvalidConfig { line, message } => {
            return match line {
                Some(line) => format!("Configuration refused, line {line}: {message}"),
                None => format!("Configuration refused: {message}"),
            };
        }
        ErrorCode::ConfigConflict { .. } => {
            "The configuration changed since it was read: read it again"
        }
        ErrorCode::DeletionsNotAllowed => "The plan deletes items: deletions refused",
        ErrorCode::TotalQuotaLocked => "The total quota is set by the server environment",
        ErrorCode::ConfigTooLarge => "Configuration too large to send",
        ErrorCode::ShareLimitReached => "Three screen shares are already running in this channel",
        ErrorCode::WebcamLimitReached => "Too many webcams are already on in this channel",
        ErrorCode::ReactionLimitReached => "This message already has 5 different reactions.",
        ErrorCode::PinLimitReached => "This channel already has 50 pinned messages.",
        // Texts of F318.
        ErrorCode::ConversationFull => "A group has 10 participants at most.",
        ErrorCode::ConversationLimitReached => "Limit of 100 groups reached.",
        // Texts of F335 and F336, without any other detail.
        ErrorCode::DirectUnavailable => CommonLabel::DirectUnavailable.text(Lang::En),
        ErrorCode::BlockLimitReached => "You have already blocked 100 members.",
        ErrorCode::MalformedMessage
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::InvalidAdminToken
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::StorageQuotaReached { .. }
        | ErrorCode::TooManyUploads
        | ErrorCode::UnknownUpload
        | ErrorCode::UploadIncomplete
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::NotAnImage
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ServerPhotoDisabled
        | ErrorCode::InvalidTheme
        | ErrorCode::BackgroundTooLarge => "Request refused by the server",
    };
    text.to_owned()
}

fn request_error(error: &RequestError, zone: TimeZoneChoice) -> String {
    match error {
        RequestError::UnknownServer => "Server removed".to_owned(),
        RequestError::NotConnected | RequestError::StillRunning => {
            "Not connected to the server".to_owned()
        }
        RequestError::Interrupted => "Connection lost before the answer".to_owned(),
        RequestError::Reserved | RequestError::Inconsistent => "Not available here".to_owned(),
        RequestError::UnknownValue => VersionText::UnknownValue.text(Lang::En).to_owned(),
        RequestError::Rejected(code) => refusal(code, zone),
    }
}

fn banned(expiry: BanExpiry, zone: TimeZoneChoice) -> String {
    match expiry {
        BanExpiry::Permanent => "Permanently banned from this server".to_owned(),
        BanExpiry::Until { at } => {
            format!("Banned until {}", zone.format_in(at, Lang::En))
        }
    }
}

fn unusable(why: &UnusableAddress) -> String {
    match why {
        UnusableAddress::InvalidHost(host) => format!("invalid host name: {host}"),
        UnusableAddress::MissingCertificate => "the server presented no certificate".to_owned(),
    }
}
