//! Dropdowns of the administration menu (F485): settings of a channel (F13,
//! F26, F57, F199). Each choice sends the request the
//! button sent before; titles and values in both languages.

use crate::state::Role;
use disvoice_protocol::{
    Bitrate, ChannelFormatting, ChannelKind, ClientMessage, HistoryMode, SettingValue,
    SettingsRequest, SettingsScope,
};

use super::admin_channels::{layout, open_settings};
use super::storage::panel;
use super::{DISCUSSION, Harness, SALON, channel};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, Intent};
use crate::app::view::SelectView;
use crate::i18n::{AdminAction, LanguageChoice};
use crate::servers::ServerId;

const A: ServerId = ServerId(1);

fn menu(language: LanguageChoice) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::SetLanguage(language));
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness
}

fn labels(view: &SelectView) -> Vec<&str> {
    view.options
        .iter()
        .map(|option| option.label.as_str())
        .collect()
}

fn ticked(view: &SelectView) -> Vec<&str> {
    let chosen = view.options.iter().filter(|option| option.chosen);
    chosen.map(|option| option.label.as_str()).collect()
}

/// The only request of these commands, under this name.
fn admin_request(commands: &[Command], action: AdminAction) -> ClientMessage {
    match commands {
        [
            Command::Request {
                server: A,
                message,
                purpose: Purpose::Change(change),
            },
        ] if change.action == action => {
            assert_eq!(change.request, *message, "what would be sent again");
            message.clone()
        }
        other => panic!("one request {action:?} expected, got {other:?}"),
    }
}

/// The channel takes this value as its own.
fn set_to(id: u64, value: SettingValue) -> ClientMessage {
    let channel_id = channel(id);
    let scope = SettingsScope::Channel { channel_id };
    ClientMessage::Settings(SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    })
}

/// F485, F57: the history.
#[test]
fn the_history_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    let view = open_settings(&mut harness, DISCUSSION).history;
    assert_eq!(
        (view.title.as_str(), view.value.as_str()),
        ("Historique", "Depuis l'arrivée")
    );
    assert_eq!(
        labels(&view),
        [
            "Comme la catégorie (Depuis l'arrivée)",
            "Depuis l'arrivée",
            "Complet"
        ]
    );
    assert_eq!(
        admin_request(&harness.choose(&view, "Complet"), AdminAction::History),
        set_to(
            DISCUSSION,
            SettingValue::History {
                history: HistoryMode::Full,
            }
        )
    );
    assert!(harness.choose(&view, "Depuis l'arrivée").is_empty());
}

/// F485, F199: the formatting.
#[test]
fn the_formatting_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    let view = open_settings(&mut harness, DISCUSSION).formatting;
    assert_eq!(view.title, "Mise en forme");
    assert_eq!(
        labels(&view),
        ["Comme la catégorie (Activée)", "Activée", "Désactivée"]
    );
    let commands = harness.choose(&view, "Désactivée");
    assert_eq!(
        admin_request(&commands, AdminAction::Formatting),
        set_to(
            DISCUSSION,
            SettingValue::Formatting {
                formatting: ChannelFormatting::Disabled,
            }
        )
    );
}

fn bitrate(kbps: u32) -> Bitrate {
    Bitrate::from_kbps(kbps).unwrap()
}

/// The server says the salon now has this bitrate.
fn announced_bitrate(harness: &mut Harness, kbps: u32) {
    layout(harness, |_, channels| {
        for info in channels {
            if let ChannelKind::Voice { bitrate: old, .. } = &mut info.kind {
                *old = bitrate(kbps);
            }
        }
    });
}

/// F485, F26: the bitrate, in the steps of before; a value set elsewhere is
/// shown as it is, ticked, at its place.
#[test]
fn the_bitrate_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    assert_eq!(open_settings(&mut harness, DISCUSSION).bitrate, None);
    let view = open_settings(&mut harness, SALON)
        .bitrate
        .expect("voice channel");
    assert_eq!(view.title, "Débit");
    assert_eq!(labels(&view)[0], "Comme la catégorie (64 kbit/s)");
    assert_eq!(
        labels(&view)[1..],
        [32, 48, 64, 80, 96, 112, 128].map(|kbps| format!("{kbps} kbit/s"))
    );
    assert_eq!(ticked(&view), ["64 kbit/s"]);
    let commands = harness.choose(&view, "128 kbit/s");
    assert_eq!(
        admin_request(&commands, AdminAction::Bitrate),
        set_to(
            SALON,
            SettingValue::Bitrate {
                bitrate: bitrate(128),
            }
        )
    );
    announced_bitrate(&mut harness, 40);
    let view = open_settings(&mut harness, SALON)
        .bitrate
        .expect("voice channel");
    assert_eq!(view.value, "40 kbit/s");
    assert_eq!(ticked(&view), ["40 kbit/s"]);
    assert_eq!(labels(&view)[1..4], ["32 kbit/s", "40 kbit/s", "48 kbit/s"]);
    assert!(harness.choose(&view, "40 kbit/s").is_empty());
}

/// F485: every title, current value and offered value in English.
#[test]
fn the_dropdowns_in_english() {
    let mut harness = menu(LanguageChoice::En);
    let salon = open_settings(&mut harness, SALON);
    let views = [
        panel(&harness).channels.new_parent,
        salon.bitrate.expect("voice channel"),
        salon.history,
        salon.formatting,
    ];
    let shown = views
        .each_ref()
        .map(|view| (view.title.as_str(), view.value.as_str()));
    assert_eq!(
        shown,
        [
            ("Category", "No category"),
            ("Bitrate", "64 kbit/s"),
            ("History", "Since joining"),
            ("Formatting", "On"),
        ]
    );
    let [category, bitrate, history, formatting] = views;
    assert_eq!(labels(&category), ["No category", "Jeux", "Vide"]);
    assert_eq!(labels(&bitrate)[0], "Same as the category (64 kbit/s)");
    assert_eq!(
        labels(&bitrate)[1..],
        [32, 48, 64, 80, 96, 112, 128].map(|kbps| format!("{kbps} kbit/s"))
    );
    assert_eq!(
        labels(&history),
        [
            "Same as the category (Since joining)",
            "Since joining",
            "Full"
        ]
    );
    assert_eq!(
        labels(&formatting),
        ["Same as the category (On)", "On", "Off"]
    );
}
