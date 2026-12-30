//! Menu of a message (F226): at most one open, on a message of the shown
//! chat. It closes on a choice (every entry sends its own action), on a
//! click outside, on Escape before anything else of the chat, and when its
//! message, its channel or its server is no longer shown. Where it is
//! drawn on screen is the interface's business.

use disvoice_protocol::{ChannelId, MessageId};

use super::super::command::Command;
use super::super::intent::{
    FilesIntent, Intent, MessageMenuIntent, NotifyIntent, PictureIntent, ReactIntent, VideoIntent,
};
use super::super::states::ServerStates;
use super::{AppModel, share_viewer};
use crate::servers::ServerId;

/// Message whose menu is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    chat: (ServerId, ChannelId),
    message: MessageId,
}

/// Menu of a message, open or not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MessageMenu {
    open: Option<Spot>,
}

impl MessageMenu {
    /// Is the menu open on this message of this chat?
    pub(crate) fn is_open_on(&self, chat: (ServerId, ChannelId), message: MessageId) -> bool {
        self.open == Some(Spot { chat, message })
    }

    /// Closes the menu; `true` if it was open.
    fn close(&mut self) -> bool {
        self.open.take().is_some()
    }
}

impl AppModel {
    /// Before any action: an open menu closes, except for what is not a
    /// gesture of the user (system, thread position, other windows, the
    /// pointer over a reaction) and for the opening of a menu, which
    /// replaces it. Escape that closes the menu does nothing else: it goes
    /// before the lists, the picker, the editing and the reply band (F226).
    /// `true` if the action is used up.
    pub(super) fn message_menu_takes(&mut self, intent: &Intent) -> bool {
        if keeps_menu(intent) || !self.message_menu.close() {
            return false;
        }
        *intent == Intent::Cancel
    }

    /// Right click on a message, or "…" (F226): one menu at a time, on a
    /// message of the shown chat. The emoji picker closes.
    pub(super) fn message_menu_intent(
        &mut self,
        action: MessageMenuIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            MessageMenuIntent::Open(message) => {
                if let Some(chat) = self.chat_shown(states)
                    && shows(states, chat, message)
                {
                    self.reacting.close_picker();
                    self.message_menu.open = Some(Spot { chat, message });
                }
            }
            // Already closed by `message_menu_takes`.
            MessageMenuIntent::Close => {}
        }
        Vec::new()
    }

    /// After an action or an event: the menu closes when its message is
    /// deleted or unloaded, when another channel or server is shown, or
    /// when something covers the chat.
    pub(super) fn settle_message_menu(&mut self, states: &dyn ServerStates) {
        let Some(spot) = self.message_menu.open else {
            return;
        };
        let still = self.chat_shown(states) == Some(spot.chat)
            && self.nothing_over_the_chat()
            && shows(states, spot.chat, spot.message);
        if !still {
            self.message_menu.close();
        }
    }
}

/// Is this message loaded in this chat?
fn shows(
    states: &dyn ServerStates,
    (server, channel): (ServerId, ChannelId),
    id: MessageId,
) -> bool {
    states
        .state(server)
        .is_some_and(|state| state.loaded_message(channel, id).is_some())
}

impl AppModel {
    /// Any other action closes the server menu (F65), the
    /// "Notifications" menu (F342; a level chosen in it closes it
    /// itself, once it has read its server), the menu of a participant
    /// (F380) and the library's;
    /// the share window or the bubble that moves, what the system says and the reports
    /// of what the screen drew are not one.
    pub(super) fn close_menus_for(&mut self, intent: &Intent) {
        let keeps = matches!(
            intent,
            Intent::ToggleServerMenu
                | Intent::PlaceViewerWindow(..)
                | Intent::Video(VideoIntent::MoveBubble(..))
                | Intent::SystemAppearance(_)
                | Intent::Notify(NotifyIntent::Authorization(_) | NotifyIntent::SetLevel(..))
        );
        if !keeps && !intent.reports_drawing() {
            self.server_menu = None;
            self.notifications.menu = None;
            self.direct.participant_menu = None;
            self.shelf.close_menu_unless(intent);
        }
    }
}

/// Actions that leave an open menu as it is: what is not a gesture of the
/// user (system, thread position, other windows, the pointer over a
/// reaction or a picture), and the opening of a menu, which replaces it. Every variant
/// is named: a new action must say whether it closes the menu.
pub(super) fn keeps_menu(intent: &Intent) -> bool {
    match intent {
        Intent::SystemAppearance(_) | Intent::ThreadScrolled(_) | Intent::ReleaseSlider(_) => true,
        // The menu of the server opens the dialog: a window, like the others.
        Intent::ServerPhoto(_) => false,
        Intent::FieldLeft(_) | Intent::PlacePlayerWindow(_) | Intent::HoverNotice(_) => true,
        Intent::PlaceViewerWindow(..) | Intent::Share(_) | Intent::Video(_) | Intent::Slide(..) => {
            intent.reports_drawing() || share_viewer::from_viewer_windows(intent)
        }
        Intent::MessageMenu(action) => match action {
            MessageMenuIntent::Open(_) => true,
            MessageMenuIntent::Close => false,
        },
        Intent::Select(_) => false,
        Intent::Gesture(_) => false,
        Intent::React(action) => match action {
            ReactIntent::Pointer(..) => true,
            ReactIntent::OpenForDraft
            | ReactIntent::OpenForMessage(_)
            | ReactIntent::ClosePicker
            | ReactIntent::ShowCategory(_)
            | ReactIntent::Pick(_)
            | ReactIntent::PickFirst
            | ReactIntent::Toggle(..)
            | ReactIntent::Clear(..) => false,
        },
        Intent::Webcam(_) | Intent::Launcher(_) => false,
        Intent::Playback(action) => action.is_report(),
        Intent::PlaybackOrder(..) | Intent::MusicCard(_) | Intent::StepSlider(..) => false,
        // Typing and forms.
        Intent::Edit(..) | Intent::Submit(_) | Intent::Cancel | Intent::DismissOutside => false,
        Intent::FocusNext(_) | Intent::FocusPrevious(_) | Intent::ArrowUp(_) => false,
        Intent::ArrowDown(_) | Intent::PickSuggestion(_) | Intent::Caret(..) => false,
        Intent::Format(..) | Intent::OpenAddServer | Intent::ConfirmAddServer => false,
        Intent::OpenInvite(_) | Intent::InviteCopied | Intent::ConfirmPassword => false,
        // Navigation and the thread.
        Intent::SelectServer(_) | Intent::OpenHome | Intent::OpenServers => false,
        Intent::OpenCall | Intent::OpenHomeCard(_) | Intent::Reconnect(_) => false,
        Intent::RemoveServer(_) | Intent::ConfirmRemoveServer | Intent::SelectChannel(_) => false,
        Intent::LoadOlder | Intent::JumpToMessage(..) | Intent::LoadNewer => false,
        Intent::BackToLatest | Intent::SendDraft | Intent::StartEdit(_) => false,
        Intent::DeleteMessage(_) | Intent::RevealSpoiler(..) | Intent::TrustCertificate => false,
        Intent::RejectCertificate | Intent::DismissNotice(_) | Intent::OpenHomeChannel(..) => false,
        Intent::JoinFromHome(..) | Intent::ShowAllMentions | Intent::Library(_) => false,
        Intent::Friends(_) | Intent::LinkPreview(_) => false,
        Intent::Pins(_) | Intent::Reply(_) | Intent::Search(_) | Intent::Direct(_) => false,
        Intent::Files(FilesIntent::Pictures(
            PictureIntent::Hover(_) | PictureIntent::Unhover(_),
        )) => true,
        Intent::Files(_) | Intent::Gifs(_) => intent.reports_drawing(),
        // Voice, settings and administration.
        Intent::JoinVoice(_) | Intent::LeaveVoice | Intent::ToggleMic => false,
        Intent::ToggleDeafen | Intent::MemberCard(_) | Intent::OpenSettings => false,
        Intent::ShowSettingsTab(_) | Intent::FilterLogs(_) | Intent::ToggleAdvancedAudio => false,
        Intent::ClickVersion(_) | Intent::ExportLogs(_) | Intent::ToggleServerMenu => false,
        Intent::SelectInput(_) | Intent::SelectOutput(_) | Intent::SetNoiseReduction(_) => false,
        Intent::SetActivation(_) | Intent::StartKeyCapture | Intent::CaptureKey(_) => false,
        Intent::CaptureMouse(..) | Intent::ModifiersChanged(_) | Intent::EditShortcut(_) => false,
        Intent::ClearShortcut(_) | Intent::StartMicTest | Intent::StopMicTest => false,
        Intent::ToggleEchoCancellation | Intent::Cues(_) | Intent::Unheard(_) => false,
        Intent::SetTheme(_)
        | Intent::Theme(_)
        | Intent::ServerTheme(_)
        | Intent::ToggleFixedBackdrop
        | Intent::ToggleServerThemes => false,
        Intent::SetLanguage(_) | Intent::PathChosen(_) | Intent::ExportIdentity => false,
        Intent::ImportIdentity | Intent::ConfirmImport | Intent::OpenAdminToken => false,
        Intent::RedeemToken | Intent::Admin(_) | Intent::Moderate(_) => false,
        Intent::Storage(_) | Intent::Profile(_) | Intent::Quit => false,
        Intent::Desktop(_) => intent.reports_drawing(),
        Intent::Notify(action) => matches!(action, NotifyIntent::Authorization(_)),
    }
}
