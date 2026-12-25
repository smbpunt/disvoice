//! What the system tells late (F324, F350, F355, F129 extended): the
//! window's state, unknown before the interface says it; the icon that
//! arrives after launch; the refusal of the launch at session start.

use disvoice_protocol::ServerMessage;

use super::desktop::{connected, foreground, open_appearance, settings, system_says};
use super::{ANNONCES, BOB, Harness, message, themes};
use crate::app::command::Command;
use crate::app::desktop::CloseAction;
use crate::app::intent::{DesktopIntent, Intent};
use crate::app::model::AppModel;
use crate::app::model::autostart::AutostartOutcome;
use crate::app::time::TimeZoneChoice;
use crate::desktop::{AutostartError, LaunchOrigin};
use crate::server_list::ServerList;
use crate::servers::ServerId;

/// F324: before the interface says where the window is, nothing is
/// marked read.
#[test]
fn the_window_is_in_the_background_until_the_interface_says() {
    let model = AppModel::new(ServerList::default(), TimeZoneChoice::Fixed(0), themes());
    assert!(!model.desktop.foreground);
    let mut harness = connected();
    foreground(&mut harness, false);
    let arrived = harness.message(
        ServerId(1),
        ServerMessage::MessageCreated {
            message: message(30, ANNONCES, BOB),
        },
    );
    assert!(
        !arrived
            .iter()
            .any(|command| matches!(command, Command::MarkRead { .. }))
    );
}

/// F350: the icon in place after launch (Windows, notification area not
/// ready at session start), the close button hides; gone, it quits.
#[test]
fn the_close_button_follows_the_icon_arriving_late() {
    let mut harness = Harness::new();
    harness
        .model
        .set_desktop(false, false, LaunchOrigin::Session);
    assert_eq!(harness.view().desktop.close, CloseAction::Quit);
    let arrived = harness.intent(Intent::Desktop(DesktopIntent::TrayAvailable(true)));
    assert!(arrived.is_empty());
    assert_eq!(harness.view().desktop.close, CloseAction::Hide);
    harness.intent(Intent::Desktop(DesktopIntent::TrayAvailable(false)));
    assert_eq!(harness.view().desktop.close, CloseAction::Quit);
}

/// F355, F129 extended: a change the system refuses brings the box back
/// to what the system says, with a note; the next good reading clears it.
#[test]
fn a_refused_autostart_change_is_said_next_to_the_box() {
    let mut harness = connected();
    open_appearance(&mut harness);
    system_says(&mut harness, Ok(false));
    harness.intent(Intent::Desktop(DesktopIntent::ToggleAutostart));
    assert!(settings(&harness).autostart.on);
    harness.model.autostart_done(AutostartOutcome {
        reading: Ok(false),
        refused: Some(AutostartError::System("denied".into())),
    });
    let shown = settings(&harness).autostart;
    assert!(!shown.on && shown.enabled);
    assert_eq!(
        shown.note.as_deref(),
        Some("Le système a refusé ce changement.")
    );
    // A reading that fails keeps the box and says it too.
    harness.model.autostart_done(AutostartOutcome {
        reading: Err(AutostartError::System("unreadable".into())),
        refused: None,
    });
    assert!(!settings(&harness).autostart.on);
    assert!(settings(&harness).autostart.note.is_some());
    system_says(&mut harness, Ok(true));
    let shown = settings(&harness).autostart;
    assert!(shown.on && shown.note.is_none());
}
