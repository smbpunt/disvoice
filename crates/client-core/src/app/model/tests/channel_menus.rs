//! Dropdowns of the administration menu (F485): settings of a channel (F13,
//! F26, F57, F73, F119, F199, F236). Each choice sends the request the
//! button sent before; titles and values in both languages.

use disvoice_protocol::{
    Bitrate, CategoryId, ChannelAudience, ChannelFormatting, ChannelKind, ClientMessage,
    FilePolicy, FileRequest, HistoryMode, Position, Role, ServerMessage, SharePolicy,
};

use super::admin_channels::open_settings;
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
                purpose: Purpose::Admin(named),
            },
        ] if *named == action => message.clone(),
        other => panic!("one request {action:?} expected, got {other:?}"),
    }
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
    assert_eq!(labels(&view), ["Depuis l'arrivée", "Complet"]);
    assert_eq!(
        admin_request(&harness.choose(&view, "Complet"), AdminAction::History),
        ClientMessage::SetChannelHistory {
            channel_id: channel(DISCUSSION),
            history: HistoryMode::Full,
        }
    );
    assert!(harness.choose(&view, "Depuis l'arrivée").is_empty());
}

/// F485, F73: the access.
#[test]
fn the_access_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    let view = open_settings(&mut harness, DISCUSSION).audience;
    assert_eq!(view.title, "Qui voit le canal");
    assert_eq!(labels(&view), ["Pour tous", "Réservé aux admins"]);
    let commands = harness.choose(&view, "Réservé aux admins");
    assert_eq!(
        admin_request(&commands, AdminAction::Audience),
        ClientMessage::SetChannelAudience {
            channel_id: channel(DISCUSSION),
            audience: ChannelAudience::Admins,
        }
    );
}

/// F485, F199: the formatting.
#[test]
fn the_formatting_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    let view = open_settings(&mut harness, DISCUSSION).formatting;
    assert_eq!(view.title, "Mise en forme");
    assert_eq!(labels(&view), ["Activée", "Désactivée"]);
    let commands = harness.choose(&view, "Désactivée");
    assert_eq!(
        admin_request(&commands, AdminAction::Formatting),
        ClientMessage::SetChannelFormatting {
            channel_id: channel(DISCUSSION),
            formatting: ChannelFormatting::Disabled,
        }
    );
}

/// F485, F236: the files, with their own request.
#[test]
fn the_files_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    let view = open_settings(&mut harness, DISCUSSION).files;
    assert_eq!(view.title, "Qui envoie des fichiers");
    assert_eq!(
        labels(&view),
        ["Tout le monde", "Admins seulement", "Personne"]
    );
    let commands = harness.choose(&view, "Personne");
    assert!(
        matches!(
            commands.as_slice(),
            [Command::Request {
                server: A,
                message: ClientMessage::Files(FileRequest::SetChannelFiles {
                    channel_id,
                    files: FilePolicy::Nobody,
                }),
                purpose: Purpose::ChannelFiles,
            }] if *channel_id == channel(DISCUSSION)
        ),
        "{commands:?}"
    );
}

/// F485, F119: the right to share the screen, on voice channels only.
#[test]
fn the_share_right_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    assert_eq!(open_settings(&mut harness, DISCUSSION).voice, None);
    let view = open_settings(&mut harness, SALON)
        .voice
        .expect("voice channel")
        .share;
    assert_eq!(view.title, "Partage d'écran");
    assert_eq!(
        labels(&view),
        ["Tout le monde", "Admins seulement", "Personne"]
    );
    let commands = harness.choose(&view, "Admins seulement");
    assert_eq!(
        admin_request(&commands, AdminAction::SharePolicy),
        ClientMessage::SetChannelShare {
            channel_id: channel(SALON),
            share: SharePolicy::Admins,
        }
    );
}

fn bitrate(kbps: u32) -> Bitrate {
    Bitrate::from_kbps(kbps).unwrap()
}

/// The server says the salon now has this bitrate.
fn announced_bitrate(harness: &mut Harness, kbps: u32) {
    let server = &harness.states.servers[&A];
    let categories = server.categories().to_vec();
    let mut channels = server.channels().to_vec();
    for info in &mut channels {
        if let ChannelKind::Voice { bitrate: old, .. } = &mut info.kind {
            *old = bitrate(kbps);
        }
    }
    let event = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    harness.message(A, event);
}

/// F485, F26: the bitrate, in the steps of before; a value set elsewhere is
/// shown as it is, ticked, at its place.
#[test]
fn the_bitrate_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    assert_eq!(open_settings(&mut harness, DISCUSSION).voice, None);
    let view = open_settings(&mut harness, SALON)
        .voice
        .expect("voice channel")
        .bitrate;
    assert_eq!(view.title, "Débit");
    assert_eq!(
        labels(&view),
        [32, 48, 64, 80, 96, 112, 128].map(|kbps| format!("{kbps} kbit/s"))
    );
    assert_eq!(ticked(&view), ["64 kbit/s"]);
    let commands = harness.choose(&view, "128 kbit/s");
    assert_eq!(
        admin_request(&commands, AdminAction::Bitrate),
        ClientMessage::SetChannelBitrate {
            channel_id: channel(SALON),
            bitrate: bitrate(128),
        }
    );
    announced_bitrate(&mut harness, 40);
    let view = open_settings(&mut harness, SALON)
        .voice
        .expect("voice channel")
        .bitrate;
    assert_eq!(view.value, "40 kbit/s");
    assert_eq!(ticked(&view), ["40 kbit/s"]);
    assert_eq!(labels(&view)[..3], ["32 kbit/s", "40 kbit/s", "48 kbit/s"]);
    assert!(harness.choose(&view, "40 kbit/s").is_empty());
}

/// F485, F13: the category, "no category" included; the channel goes after
/// those already there.
#[test]
fn the_category_dropdown() {
    let mut harness = menu(LanguageChoice::Fr);
    let view = open_settings(&mut harness, DISCUSSION).category;
    assert_eq!(
        (view.title.as_str(), view.value.as_str()),
        ("Catégorie", "Jeux")
    );
    assert_eq!(labels(&view), ["Hors catégorie", "Jeux", "Vide"]);
    for (label, category_id, position) in [
        ("Vide", CategoryId::new(2).ok(), 0),
        ("Hors catégorie", None, 1),
    ] {
        let commands = harness.choose(&view, label);
        assert_eq!(
            admin_request(&commands, AdminAction::MoveChannel),
            ClientMessage::MoveChannel {
                channel_id: channel(DISCUSSION),
                category_id,
                position: Position(position),
            },
            "{label}"
        );
    }
}

/// F485: every title, current value and offered value in English.
#[test]
fn the_dropdowns_in_english() {
    let mut harness = menu(LanguageChoice::En);
    let salon = open_settings(&mut harness, SALON);
    let voice = salon.voice.expect("voice channel");
    let views = [
        salon.category,
        voice.bitrate,
        salon.history,
        salon.audience,
        salon.formatting,
        salon.files,
        voice.share,
    ];
    let shown = views
        .each_ref()
        .map(|view| (view.title.as_str(), view.value.as_str()));
    assert_eq!(
        shown,
        [
            ("Category", "Jeux"),
            ("Bitrate", "64 kbit/s"),
            ("History", "Since joining"),
            ("Who sees the channel", "Everyone"),
            ("Formatting", "On"),
            ("Who sends files", "Everyone"),
            ("Screen sharing", "Everyone"),
        ]
    );
    let [
        category,
        bitrate,
        history,
        audience,
        formatting,
        files,
        share,
    ] = views;
    assert_eq!(labels(&category), ["No category", "Jeux", "Vide"]);
    assert_eq!(
        labels(&bitrate),
        [32, 48, 64, 80, 96, 112, 128].map(|kbps| format!("{kbps} kbit/s"))
    );
    assert_eq!(labels(&history), ["Since joining", "Full"]);
    assert_eq!(labels(&audience), ["Everyone", "Admins only"]);
    assert_eq!(labels(&formatting), ["On", "Off"]);
    assert_eq!(labels(&files), ["Everyone", "Admins only", "Nobody"]);
    assert_eq!(labels(&share), ["Everyone", "Admins only", "Nobody"]);
}
