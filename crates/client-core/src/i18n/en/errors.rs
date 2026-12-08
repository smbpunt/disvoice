//! Erreurs du client, en anglais.

use crate::app::{AudioPrefsError, InterfacePrefsError, LibraryError};
use crate::audio::{AudioError, BoundedSetting};
use crate::connection::ConnectionError;
use crate::i18n::errors::ErrorText;
use crate::identity::IdentityError;
use crate::invite::InviteError;
use crate::known_servers::KnownServersError;
use crate::media::{MediaError, UnavailableReason};
use crate::server_list::ServerListError;
use crate::voice::VoiceError;

pub(crate) fn text(text: &ErrorText<'_>) -> String {
    match text {
        ErrorText::Invite(error) => invite(*error).to_owned(),
        ErrorText::Audio(error) => audio(error),
        ErrorText::ShareUnavailable(reason) => unavailable(*reason),
        ErrorText::Identity(error) => identity(error),
        ErrorText::AudioPrefs(error) => audio_prefs(error),
        ErrorText::InterfacePrefs(error) => interface_prefs(error),
        ErrorText::ServerList(error) => server_list(error),
        ErrorText::KnownServers(error) => known_servers(error),
        ErrorText::Media(error) => media(error),
        ErrorText::Library(error) => library(error),
    }
}

fn library(error: &LibraryError) -> String {
    match error {
        LibraryError::Io(error) => format!("server arrangement file: {error}"),
        LibraryError::Invalid(detail) => format!("invalid server arrangement: {detail}"),
        LibraryError::Version(version) => {
            format!("invalid server arrangement: unknown version {version}")
        }
    }
}

fn identity(error: &IdentityError) -> String {
    match error {
        IdentityError::Io(error) => format!("identity file: {error}"),
        IdentityError::Invalid(detail) => format!("invalid identity file: {detail}"),
        IdentityError::Random(detail) => format!("random generator unavailable: {detail}"),
        IdentityError::AlreadyExists { existing } => {
            format!("another identity already exists ({existing}); import in replace mode")
        }
    }
}

fn invite(error: InviteError) -> &'static str {
    match error {
        InviteError::TooLong => "link too long",
        InviteError::ForeignScheme => "not a disvoice:// link",
        InviteError::InvalidHost => "invalid server address",
        InviteError::InvalidPort => "invalid port",
        InviteError::MissingFingerprint => {
            "certificate fingerprint missing, the link may be truncated"
        }
        InviteError::InvalidFingerprint => {
            "invalid certificate fingerprint, the link may be truncated"
        }
        InviteError::UnexpectedParameter => "unexpected parameter in the link",
    }
}

fn audio(error: &AudioError) -> String {
    match error {
        AudioError::OutOfRange(setting) => format!("value out of range: {}", bounded(*setting)),
        AudioError::UnknownDevice(name) => format!("audio device not found: {name}"),
        AudioError::Device(detail) => format!("audio device: {detail}"),
        AudioError::Codec(detail) => format!("Opus: {detail}"),
        AudioError::Echo(detail) => format!("echo cancellation: {detail}"),
        AudioError::Denoise(detail) => format!("noise reduction: {detail}"),
        AudioError::Stopped => "audio engine stopped".to_owned(),
    }
}

fn bounded(setting: BoundedSetting) -> &'static str {
    match setting {
        BoundedSetting::MicGain => "mic gain",
        BoundedSetting::VoiceThreshold => "voice activation threshold",
        BoundedSetting::UserVolume => "user volume",
        BoundedSetting::CueVolume => "interface sounds volume",
        BoundedSetting::Bitrate => "bitrate",
    }
}

fn unavailable(reason: UnavailableReason) -> String {
    match reason {
        UnavailableReason::SystemTooOld { minimum } => format!("requires {minimum} or later"),
        UnavailableReason::NotSupported => "not supported on this system".to_owned(),
        UnavailableReason::MissingComponent { component } => {
            format!("missing system component: {component}")
        }
    }
}

fn audio_prefs(error: &AudioPrefsError) -> String {
    match error {
        AudioPrefsError::Io(error) => format!("audio settings file: {error}"),
        AudioPrefsError::Invalid(detail) => format!("invalid audio settings: {detail}"),
    }
}

fn interface_prefs(error: &InterfacePrefsError) -> String {
    match error {
        InterfacePrefsError::Io(error) => format!("interface settings file: {error}"),
        InterfacePrefsError::Invalid(detail) => format!("invalid interface settings: {detail}"),
    }
}

fn server_list(error: &ServerListError) -> String {
    match error {
        ServerListError::Io(error) => format!("server list: {error}"),
        ServerListError::Invalid(detail) => format!("invalid server list: {detail}"),
    }
}

fn known_servers(error: &KnownServersError) -> String {
    match error {
        KnownServersError::Io(error) => format!("known servers file: {error}"),
        KnownServersError::Invalid(error) => format!("invalid known servers file: {error}"),
    }
}

fn media(error: &MediaError) -> String {
    match error {
        MediaError::InvalidFrame(detail) => format!("invalid image: {detail}"),
        MediaError::Unavailable(detail) => format!("unavailable: {detail}"),
        MediaError::Codec(detail) => format!("video codec: {detail}"),
        MediaError::Audio(error) => audio(error),
        MediaError::Transport(error) => voice(error),
        MediaError::AlreadySharing => "a share is already running".to_owned(),
        MediaError::Stopped => "sharing pipeline stopped".to_owned(),
    }
}

fn voice(error: &VoiceError) -> String {
    match error {
        VoiceError::Io(error) => format!("network: {error}"),
        VoiceError::Sdp(detail) => format!("SDP: {detail}"),
        VoiceError::Rtc(detail) => format!("WebRTC: {detail}"),
        VoiceError::Closed => "voice session closed".to_owned(),
        VoiceError::Busy => "send queue full".to_owned(),
        VoiceError::Connection(error) => connection(error),
    }
}

fn connection(error: &ConnectionError) -> String {
    match error {
        ConnectionError::WebSocket(error) => format!("WebSocket: {error}"),
        ConnectionError::Closed => "connection closed".to_owned(),
        ConnectionError::Protocol(detail) => format!("protocol: {detail}"),
        ConnectionError::Rejected(code) => format!("rejected by the server: {code:?}"),
    }
}
