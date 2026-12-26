//! What each wake-up does to the displayed messages. Everything is named:
//! a new action or server message must say it, and one that may change a
//! message in any way is not [`Messages::Kept`]. The tests compare the
//! messages kept with those drawn again, whatever is named here.

use disvoice_protocol::ServerMessage;

use super::drawn::Messages;
use crate::app::intent::{Field, FilesIntent, Intent, PictureIntent};
use crate::servers::ServerEventKind;

/// What an action does to the displayed messages: typing in the composer
/// and the rows the thread drew change none of them. Not the pictures near
/// the visible zone, whose GIFs start and stop.
pub(crate) fn after_intent(intent: &Intent) -> Messages {
    use Messages::{Kept, Redrawn};
    match intent {
        Intent::Edit(Field::Composer, _) | Intent::Caret(Field::Composer, _) => Kept,
        Intent::Files(FilesIntent::Pictures(PictureIntent::Rows { .. })) => Kept,
        Intent::Edit(..) | Intent::Caret(..) | Intent::Files(_) => Redrawn,
        Intent::Submit(_) | Intent::Cancel | Intent::DismissOutside => Redrawn,
        Intent::FocusNext(_) | Intent::FocusPrevious(_) | Intent::FieldLeft(_) => Redrawn,
        Intent::ArrowUp(_) | Intent::ArrowDown(_) | Intent::PickSuggestion(_) => Redrawn,
        Intent::Format(..) | Intent::OpenAddServer | Intent::ConfirmAddServer => Redrawn,
        Intent::OpenInvite(_) | Intent::InviteCopied | Intent::ConfirmPassword => Redrawn,
        Intent::SelectServer(_) | Intent::OpenHome | Intent::OpenServers => Redrawn,
        Intent::OpenCall | Intent::OpenHomeCard(_) | Intent::Reconnect(_) => Redrawn,
        Intent::RemoveServer(_) | Intent::ConfirmRemoveServer | Intent::SelectChannel(_) => Redrawn,
        Intent::LoadOlder | Intent::JumpToMessage(..) | Intent::LoadNewer => Redrawn,
        Intent::BackToLatest | Intent::ThreadScrolled(_) | Intent::SendDraft => Redrawn,
        Intent::StartEdit(_) | Intent::DeleteMessage(_) | Intent::RevealSpoiler(..) => Redrawn,
        Intent::TrustCertificate | Intent::RejectCertificate | Intent::DismissNotice => Redrawn,
        Intent::JoinVoice(_) | Intent::LeaveVoice | Intent::ToggleMic => Redrawn,
        Intent::ToggleDeafen | Intent::Slide(..) | Intent::ReleaseSlider(_) => Redrawn,
        Intent::PlaceViewerWindow(..) | Intent::OpenSettings => Redrawn,
        Intent::ShowSettingsTab(_) | Intent::FilterLogs(_) | Intent::ToggleAdvancedAudio => Redrawn,
        Intent::ClickVersion(_) | Intent::ExportLogs(_) | Intent::ToggleServerMenu => Redrawn,
        Intent::SelectInput(_) | Intent::SelectOutput(_) | Intent::SetNoiseReduction(_) => Redrawn,
        Intent::SetActivation(_) | Intent::StartKeyCapture | Intent::CaptureKey(_) => Redrawn,
        Intent::CaptureMouse(..) | Intent::ModifiersChanged(_) | Intent::EditShortcut(_) => Redrawn,
        Intent::ClearShortcut(_) | Intent::StartMicTest | Intent::StopMicTest => Redrawn,
        Intent::ToggleEchoCancellation | Intent::Cues(_) | Intent::Unheard(_) => Redrawn,
        Intent::SetTheme(_) | Intent::Theme(_) | Intent::ToggleFixedBackdrop => Redrawn,
        Intent::SetLanguage(_) | Intent::SystemAppearance(_) | Intent::PathChosen(_) => Redrawn,
        Intent::ExportIdentity | Intent::ImportIdentity | Intent::ConfirmImport => Redrawn,
        Intent::OpenAdminToken | Intent::RedeemToken | Intent::Admin(_) => Redrawn,
        Intent::Moderate(_) | Intent::Share(_) | Intent::Video(_) | Intent::Webcam(_) => Redrawn,
        Intent::Launcher(_) | Intent::OpenHomeChannel(..) | Intent::JoinFromHome(..) => Redrawn,
        Intent::ShowAllMentions | Intent::Friends(_) | Intent::Library(_) => Redrawn,
        Intent::React(_) | Intent::Pins(_) | Intent::Reply(_) | Intent::Search(_) => Redrawn,
        Intent::MessageMenu(_) | Intent::Select(_) | Intent::Gifs(_) => Redrawn,
        Intent::Storage(_) | Intent::ServerPhoto(_) | Intent::Profile(_) => Redrawn,
        Intent::MemberCard(_) | Intent::LinkPreview(_) | Intent::Direct(_) => Redrawn,
        Intent::Desktop(_) | Intent::Notify(_) | Intent::Quit => Redrawn,
        Intent::ToggleServerThemes | Intent::ServerTheme(_) | Intent::Playback(_) => Redrawn,
        Intent::StepSlider(..) | Intent::PlaybackOrder(..) => Redrawn,
    }
}

/// What a server event, already applied to its state, does to the displayed
/// messages: only who speaks changes none of them.
pub(crate) fn after_event(event: &ServerEventKind) -> Messages {
    match event {
        ServerEventKind::Message(message) => after_message(message),
        ServerEventKind::Status(_) | ServerEventKind::Synchronized | ServerEventKind::Voice(_) => {
            Messages::Redrawn
        }
    }
}

fn after_message(message: &ServerMessage) -> Messages {
    use Messages::{Kept, Redrawn};
    use ServerMessage as M;
    match message {
        M::SpeakingChanged { .. } => Kept,
        M::Hello { .. } | M::Welcome(_) | M::Ack { .. } | M::Error { .. } => Redrawn,
        M::Disconnected { .. } | M::UserConnected { .. } | M::UserDisconnected { .. } => Redrawn,
        M::RoleChanged { .. } | M::ServerRenamed { .. } | M::ServerAccessChanged { .. } => Redrawn,
        M::DefaultBitrateChanged { .. } | M::ViewRefreshed { .. } => Redrawn,
        M::LayoutChanged { .. } | M::VoiceJoined { .. } | M::VoiceLeft { .. } => Redrawn,
        M::SelfVoiceChanged { .. } | M::SdpOffer { .. } | M::SdpAnswer { .. } => Redrawn,
        M::IceCandidate { .. } | M::VoiceTrack { .. } | M::ServerMuteChanged { .. } => Redrawn,
        M::VoiceMoved { .. } | M::ShareStarted { .. } | M::ShareStopped { .. } => Redrawn,
        M::MessageCreated { .. } | M::MessageEdited { .. } | M::MessageDeleted { .. } => Redrawn,
        M::History { .. } | M::ReactionChanged { .. } | M::ReactionCleared { .. } => Redrawn,
        M::Reactors { .. } | M::MessagePinned { .. } | M::MessageUnpinned { .. } => Redrawn,
        M::Pins { .. } | M::SearchResults { .. } | M::UploadReady { .. } | M::Gifs(_) => Redrawn,
        M::FileLimitsChanged { .. } | M::GifLibraryChanged { .. } | M::Storage(_) => Redrawn,
        M::CleanupPlan(_) | M::CleanupApplied(_) | M::HistoryReset { .. } => Redrawn,
        M::StorageAlert { .. } | M::Config(_) | M::Theme(_) => Redrawn,
        M::Profile(_) | M::Direct(_) | M::LinkPreview(_) => Redrawn,
        M::Priority(_) | M::Video(_) | M::Playback(_) => Redrawn,
    }
}
