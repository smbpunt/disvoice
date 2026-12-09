//! Mise en forme des messages vue par le modèle (F190 à F202) : chaque
//! mise en forme, bascule à chaud du réglage du canal, spoilers révélés et
//! oubliés, analyse gardée avec le message.

use std::sync::Arc;

use disvoice_protocol::{
    ChannelFormatting, ClientMessage, MessageBody, Role, ServerMessage, Timestamp,
};

use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{Look, MessageView, RichBlock, RichText};
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);

/// Les huit mises en forme dans un même message.
const ALL: &str =
    "**gras** *italique* ~~barré~~ `code` ||caché||\n```\nbloc\n```\n> cité\n- puce\n1. un";

fn harness() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness
}

/// Bob écrit `body` (message `id`) dans « annonces », le canal affiché.
fn post(harness: &mut Harness, id: u64, body: &str) {
    let mut sent = message(id, ANNONCES, BOB);
    sent.body = MessageBody::new(body).unwrap();
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
}

fn shown(harness: &Harness, id: u64) -> MessageView {
    harness
        .server_view()
        .chat()
        .expect("chat affiché")
        .messages
        .iter()
        .find(|message| message.id == message_id(id))
        .cloned()
        .expect("message affiché")
}

/// Réglage de mise en forme d'« annonces », reçu comme le fait le serveur
/// (`layout_changed`, F199) ; rend les effets.
fn set_formatting(harness: &mut Harness, formatting: ChannelFormatting) -> Vec<Command> {
    let state = harness.states.servers.get(&SERVER).expect("serveur");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.formatting = formatting;
        }
    }
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    )
}

/// Effets qui redemandent l'historique d'un canal.
fn reloads(commands: &[Command]) -> bool {
    commands.iter().any(|command| {
        matches!(
            command,
            Command::Request {
                purpose: Purpose::History(_),
                ..
            }
        )
    })
}

fn looks(text: &RichText) -> Vec<&Look> {
    text.runs().map(|run| &run.look).collect()
}

fn hidden(text: &RichText) -> usize {
    text.runs()
        .filter(|run| matches!(run.look, Look::Hidden(_)))
        .count()
}

/// F190, F191, F192 : la vue du message porte chaque mise en forme.
#[test]
fn every_format_reaches_the_message_view() {
    let mut harness = harness();
    post(&mut harness, 10, ALL);
    let text = shown(&harness, 10).text;
    let looks = looks(&text);
    let emphasis = |wanted: fn(&disvoice_text::Style) -> bool| {
        looks
            .iter()
            .any(|look| matches!(look, Look::Text(style) if wanted(style)))
    };
    assert!(emphasis(|style| style.bold));
    assert!(emphasis(|style| style.italic));
    assert!(emphasis(|style| style.strike));
    assert!(looks.contains(&&Look::Code));
    assert_eq!(hidden(&text), 1);
    let kinds: Vec<&str> = text
        .blocks
        .iter()
        .map(|block| match block {
            RichBlock::Paragraph(_) => "paragraphe",
            RichBlock::Code(_) => "code",
            RichBlock::Quote(_) => "citation",
            RichBlock::BulletList(_) => "puces",
            RichBlock::NumberedList(_) => "numéros",
        })
        .collect();
    assert_eq!(
        kinds,
        ["paragraphe", "code", "citation", "puces", "numéros"]
    );
}

/// F199, F200 : désactivée, le message s'affiche en texte brut, signes
/// compris ; réactivée, il retrouve sa mise en forme, sans rien
/// redemander au serveur.
#[test]
fn the_channel_setting_switches_without_reloading() {
    let mut harness = harness();
    post(&mut harness, 10, ALL);
    let formatted = shown(&harness, 10).text;

    let commands = set_formatting(&mut harness, ChannelFormatting::Disabled);
    assert!(!reloads(&commands), "{commands:?}");
    let raw = shown(&harness, 10).text;
    let [RichBlock::Paragraph(lines)] = raw.blocks.as_slice() else {
        panic!("texte brut attendu : {raw:?}");
    };
    let joined: Vec<String> = lines
        .iter()
        .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    assert_eq!(joined.join("\n"), ALL);
    assert_eq!(hidden(&raw), 0);

    let commands = harness.intent(Intent::Edit(Field::Composer, "x".into()));
    assert!(commands.is_empty());
    let commands = set_formatting(&mut harness, ChannelFormatting::Enabled);
    assert!(!reloads(&commands), "{commands:?}");
    assert_eq!(shown(&harness, 10).text, formatted);
}

/// F193 : un clic révèle un spoiler sur deux ; le changement de canal,
/// la modification du message et le changement de réglage le remasquent.
#[test]
fn a_revealed_spoiler_is_forgotten() {
    let mut harness = harness();
    post(&mut harness, 10, "||un|| et ||deux||");
    harness.intent(Intent::RevealSpoiler(message_id(10), 1));
    let text = shown(&harness, 10).text;
    assert_eq!(hidden(&text), 1);
    assert!(text.runs().any(|run| run.text == "deux" && run.in_spoiler));

    // Changement de canal, puis retour.
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(hidden(&shown(&harness, 10).text), 2);

    // Modification du message.
    harness.intent(Intent::RevealSpoiler(message_id(10), 0));
    assert_eq!(hidden(&shown(&harness, 10).text), 1);
    let mut edited = message(10, ANNONCES, BOB);
    edited.body = MessageBody::new("||un|| et ||trois||").unwrap();
    edited.edited_at = Some(Timestamp(1_795_784_800_000));
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    assert_eq!(hidden(&shown(&harness, 10).text), 2);

    // Changement de réglage, aller et retour.
    harness.intent(Intent::RevealSpoiler(message_id(10), 0));
    set_formatting(&mut harness, ChannelFormatting::Disabled);
    set_formatting(&mut harness, ChannelFormatting::Enabled);
    assert_eq!(hidden(&shown(&harness, 10).text), 2);
}

/// L'analyse est gardée avec le message : la frappe dans la zone
/// d'écriture, qui republie l'écran, ne la refait pas.
#[test]
fn the_analysis_is_kept_with_the_message() {
    let mut harness = harness();
    post(&mut harness, 10, ALL);
    let place = (SERVER, channel(ANNONCES), ChannelFormatting::Enabled);
    let kept = |harness: &Harness| {
        let kept = harness
            .model
            .bodies
            .shown(place, message_id(10), ALL)
            .expect("document gardé");
        Arc::clone(kept.document)
    };
    let before = kept(&harness);
    harness.intent(Intent::Edit(Field::Composer, "frappe".into()));
    post(&mut harness, 11, "autre");
    assert!(Arc::ptr_eq(&before, &kept(&harness)));
}

/// F199 : « Mise en forme : activée / désactivée » dans l'administration
/// du canal ; le clic demande l'autre réglage au serveur.
#[test]
fn an_admin_switches_the_channel_formatting() {
    let mut harness = harness();
    harness.intent(Intent::Admin(AdminIntent::Open));
    let view = harness.view();
    let admin = match view.modal {
        Some(crate::app::view::ModalView::Admin(admin)) => *admin,
        other => panic!("administration attendue : {other:?}"),
    };
    let row = admin
        .channels
        .iter()
        .find(|row| row.id == channel(ANNONCES))
        .expect("annonces");
    assert_eq!(row.formatting.label, "Mise en forme : activée");
    assert!(!row.formatting.highlighted);
    let commands = harness.intent(Intent::Admin(row.formatting.action.clone()));
    let sent = commands.iter().any(|command| {
        matches!(
            command,
            Command::Request {
                message: ClientMessage::SetChannelFormatting {
                    channel_id,
                    formatting: ChannelFormatting::Disabled,
                },
                ..
            } if *channel_id == channel(ANNONCES)
        )
    });
    assert!(sent, "{commands:?}");
}
