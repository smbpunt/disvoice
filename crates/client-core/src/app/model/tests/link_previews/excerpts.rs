//! F383: no preview in an excerpt. A message carrying a preview, with a
//! title found nowhere else, gives neither notification, nor "Talking about
//! you", nor pinned list, nor search result that shows it; the quote of a
//! reply cannot carry one (`QuotedContent` has no preview).

use crate::state::Role;
use disvoice_protocol::{
    HistoryState, LinkPreviewEvent, MentionSet, MentionedUsers, MessageBody, MessageContent,
    PinState, ServerMessage,
};

use super::super::pins::{SERVER, items, opened, toggle};
use super::super::{ANNONCES, BOB, DISCUSSION, Harness, ME, channel, message, message_id, user};
use super::{URL, page};
use crate::app::command::{Command, NotifyCommand};
use crate::app::intent::{DesktopIntent, Intent};

/// Title of the preview, written nowhere else.
const TITLE: &str = "Titre-de-l-apercu";

fn carrying(id: u64, place: u64) -> disvoice_protocol::ChatMessage {
    let mut sent = message(id, place, BOB);
    sent.content = MessageContent::text(MessageBody::new(format!("@alice {URL}")).unwrap());
    sent.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    sent.link_preview = Some(page(URL, "exemple.fr", TITLE));
    sent
}

fn quiet(commands: &[Command]) {
    assert!(!format!("{commands:?}").contains(TITLE), "{commands:?}");
}

/// The notification and "Talking about you" of a mention that carries a
/// preview show its text only.
#[test]
fn neither_the_notification_nor_the_home_show_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: carrying(40, DISCUSSION),
        },
    );
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::Notify(NotifyCommand::Show(_)))),
        "the mention notifies: {commands:?}"
    );
    quiet(&commands);
    let added = LinkPreviewEvent::LinkPreviewAdded {
        channel_id: channel(DISCUSSION),
        message_id: message_id(40),
        preview: page(URL, "exemple.fr", TITLE),
    };
    quiet(&harness.message(SERVER, ServerMessage::LinkPreview(added)));
    harness.intent(Intent::OpenHome);
    let home = format!("{:?}", harness.view());
    assert!(home.contains("@alice"), "the excerpt is there");
    assert!(!home.contains(TITLE), "{home}");
}

/// The pinned list shows the excerpt of a pinned message, not its preview.
#[test]
fn the_pinned_list_does_not_show_it() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let mut pinned = carrying(120, ANNONCES);
    pinned.pin = PinState::Pinned;
    harness.message(
        SERVER,
        ServerMessage::Pins {
            channel_id: channel(ANNONCES),
            messages: vec![pinned],
            state: HistoryState::Complete,
        },
    );
    let listed = items(&harness);
    assert_eq!(listed.len(), 1);
    assert!(!format!("{listed:?}").contains(TITLE), "{listed:?}");
}

/// The other excerpts (search results, last message of a conversation,
/// quote of a reply) are built without the view of a preview: only the
/// message of the thread builds one.
#[test]
fn only_the_message_of_the_thread_builds_a_preview() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/view");
    let mut pending = vec![root.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("folder") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let name = path.strip_prefix(&root).expect("under view");
            let name = name.to_string_lossy().replace('\\', "/");
            let text = std::fs::read_to_string(&path).expect("text");
            let builds = text.contains("link_preview::preview(");
            assert_eq!(builds, name == "message.rs", "{name}");
            let names = text.contains("LinkPreviewView");
            let allowed = ["link_preview.rs", "mod.rs", "message.rs"].contains(&name.as_str());
            assert!(!names || allowed, "{name}");
        }
    }
}
