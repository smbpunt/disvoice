//! F396: "Hide link previews", for me only and every server, under "Hide
//! profile pictures"; F399 on the client: a server that disables the
//! previews hides them without erasing anything, and they come back.

use disvoice_protocol::{DirectEvent, FeatureState, ServerFeatures, ServerMessage};

use super::{Harness, SERVER, URL, visible, with_preview};
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::LinkPreviews;
use crate::app::view::{AppearanceView, CheckboxView, ModalView, SettingsView};

fn appearance(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(appearance) => *appearance,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

fn hide_box(harness: &Harness) -> CheckboxView {
    appearance(harness).hide_previews
}

fn saved(commands: &[Command]) -> Option<LinkPreviews> {
    commands.iter().find_map(|command| match command {
        Command::SaveInterface(prefs) => Some(prefs.link_previews),
        _ => None,
    })
}

#[test]
fn the_box_hides_every_preview_and_is_saved() {
    let mut harness = with_preview(URL);
    assert!(visible(&harness));
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let unticked = hide_box(&harness);
    assert!(!unticked.on, "unticked by default");
    assert_eq!(unticked.label, "Masquer les aperçus de liens");
    let commands = harness.intent(unticked.intent);
    assert_eq!(saved(&commands), Some(LinkPreviews::Hidden));
    assert!(
        matches!(commands.as_slice(), [Command::SaveInterface(_)]),
        "the server knows nothing of it: {commands:?}"
    );
    assert!(hide_box(&harness).on);
    harness.intent(Intent::Cancel);
    assert!(!visible(&harness));
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let commands = harness.intent(hide_box(&harness).intent);
    assert_eq!(saved(&commands), Some(LinkPreviews::Shown));
    harness.intent(Intent::Cancel);
    assert!(visible(&harness));
}

fn features(harness: &mut Harness, link_previews: FeatureState) {
    let features = ServerFeatures {
        link_previews,
        ..ServerFeatures::default()
    };
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }),
    );
}

#[test]
fn a_server_that_disables_them_hides_them_without_erasing() {
    let mut harness = with_preview(URL);
    features(&mut harness, FeatureState::Disabled);
    assert!(!visible(&harness));
    features(&mut harness, FeatureState::Enabled);
    assert!(visible(&harness));
}
