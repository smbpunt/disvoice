//! What goes through whatever is open, and through each window.

use super::super::super::intent::{
    DesktopIntent, DirectIntent, Field, GestureIntent, Intent, LinkPreviewIntent, NotifyIntent,
    ParticipantIntent, ServerThemeIntent, ThemeIntent, WebcamIntent,
};
use super::super::super::modal::Modal;
use super::super::share_viewer;

/// Action that goes through wherever another goes through: Tab, the arrows and the
/// cursor where Enter goes through in this field; a proposed nickname and a
/// formatting button, where the composer goes through (F113, F195).
pub(super) fn same_rights_as(intent: &Intent) -> Option<Intent> {
    if let Intent::FocusNext(field)
    | Intent::FocusPrevious(field)
    | Intent::ArrowUp(field)
    | Intent::ArrowDown(field)
    | Intent::Caret(field, _) = intent
    {
        return Some(Intent::Submit(*field));
    }
    if let Intent::Gesture(GestureIntent::EditName(_)) = intent {
        return Some(Intent::Submit(Field::Rename));
    }
    if let Intent::PickSuggestion(_) | Intent::Format(..) = intent {
        return Some(Intent::Submit(Field::Composer));
    }
    None
}

/// Actions that go through whatever is open on screen.
pub(super) fn always_accepted(intent: &Intent) -> bool {
    // A clicked link arrives at any time: the model decides (F105).
    // The windows of the watched share are not under the popups of the
    // main window (F154).
    // What the system says (appearance) always goes through. The release
    // of a slider too: it only records a value already
    // applied, a popup opened in the meantime must not lose it.
    // The thread's position (F214) is a fact, reported at any time.
    // The other actions of a dropdown only reach the open one.
    // Quitting (F356) and the icon's menu (F352) always go through: the
    // window may be hidden behind its popups.
    // Turning one's webcam off too.
    // The system's file picker answers whatever has opened since; what the
    // import has to say waits in its tab (F500).
    matches!(
        intent,
        Intent::OpenInvite(_)
            | Intent::SystemAppearance(_)
            | Intent::ReleaseSlider(_)
            | Intent::Select(_)
            | Intent::Quit
            | Intent::Theme(ThemeIntent::Import(_))
            | Intent::ServerTheme(ServerThemeIntent::Choose(..))
            | Intent::Webcam(WebcamIntent::Stop)
            | Intent::Desktop(DesktopIntent::Tray(_))
            | Intent::Notify(NotifyIntent::Authorization(_) | NotifyIntent::Clicked(_))
    ) || intent.reports_drawing()
        || share_viewer::from_viewer_windows(intent)
}

/// Only the actions of the open popup go through.
pub(super) fn modal_accepts(modal: &Modal, intent: &Intent) -> bool {
    match modal {
        Modal::Fingerprint(_) => matches!(
            intent,
            Intent::TrustCertificate | Intent::RejectCertificate | Intent::DismissOutside
        ),
        Modal::InviteMismatch(_) => matches!(intent, Intent::Cancel | Intent::DismissOutside),
        Modal::Password(_) => matches!(
            intent,
            Intent::Edit(Field::PromptPassword, _)
                | Intent::Submit(Field::PromptPassword)
                | Intent::ConfirmPassword
                | Intent::Cancel
                | Intent::DismissOutside
        ),
        Modal::ConfirmRemoval(_) => matches!(
            intent,
            Intent::ConfirmRemoveServer | Intent::Cancel | Intent::DismissOutside
        ),
        Modal::ConfirmLeave(..) => matches!(
            intent,
            Intent::Direct(DirectIntent::ConfirmLeave) | Intent::Cancel | Intent::DismissOutside
        ),
        Modal::ConfirmRemove(..) => matches!(
            intent,
            Intent::Direct(DirectIntent::Participant(ParticipantIntent::ConfirmRemove))
                | Intent::Cancel
                | Intent::DismissOutside
        ),
        Modal::ServerPhoto(_) => matches!(
            intent,
            Intent::ServerPhoto(_) | Intent::Cancel | Intent::DismissOutside
        ),
        Modal::OpenLink(_) => matches!(
            intent,
            Intent::LinkPreview(LinkPreviewIntent::Opened)
                | Intent::Cancel
                | Intent::DismissOutside
        ),
    }
}
