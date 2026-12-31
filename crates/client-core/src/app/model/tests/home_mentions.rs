//! "Talking about you" (F170): one entry per room, sorted, with the
//! text of a mention received since launch, three entries then
//! "See the other {n} mentions", a click opens the room.

use crate::state::Role;
use disvoice_protocol::{MentionSet, MentionedUsers, MessageBody, ServerMessage};

use super::home::{busy, set_unread, unread};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, channel, message, user};
use crate::app::Monogram;
use crate::app::intent::{CardTarget, Intent};
use crate::app::view::{ExcerptLook, ExcerptPart, MentionEntryView, MentionMessageView};
use crate::servers::ServerId;

fn places(entries: &[MentionEntryView]) -> Vec<&str> {
    entries.iter().map(|entry| entry.place.as_str()).collect()
}

/// F170: personal mentions, then `@all`, then order of
/// `servers.json`; three entries then the rest on request; without a
/// mention, no column.
#[test]
fn entries_are_sorted_and_folded() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(
        &mut harness,
        1,
        "Un",
        vec![unread(ANNONCES, 3, 0, 2), unread(DISCUSSION, 20, 0, 0)],
    );
    set_unread(
        &mut harness,
        2,
        "Deux",
        vec![
            unread(ANNONCES, 1, 1, 0),
            unread(DISCUSSION, 2, 1, 1),
            unread(SALON, 1, 0, 2),
        ],
    );
    harness.intent(Intent::OpenHome);
    let page = busy(&harness);
    assert_eq!(
        places(&page.mentions),
        ["Deux · #discussion", "Deux · #annonces", "Un · #annonces"]
    );
    assert_eq!(page.more_mentions.as_deref(), Some("Voir l'autre mention"));
    let first = &page.mentions[0];
    assert_eq!((first.count.as_str(), &first.message), ("2", &None));
    assert_eq!(first.monogram, Monogram::of("Deux"));
    harness.intent(Intent::ShowAllMentions);
    let page = busy(&harness);
    assert_eq!(page.mentions.len(), 4);
    assert_eq!(page.mentions[3].place, "Deux · #salon");
    assert_eq!(page.more_mentions, None);
    // Going back to the home folds the column.
    harness.intent(Intent::OpenHome);
    assert_eq!(busy(&harness).mentions.len(), 3);
    // Plus de mention : plus de colonne.
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 20, 0, 0)]);
    set_unread(&mut harness, 2, "Deux", Vec::new());
    let page = busy(&harness);
    assert!(page.mentions.is_empty());
    assert_eq!(page.more_mentions, None);
}

/// F170: a mention received since launch shows its author, its
/// time and its text; a click opens the room.
#[test]
fn a_live_mention_shows_its_text_and_opens_its_channel() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    let mut mention = message(50, DISCUSSION, BOB);
    mention.content =
        disvoice_protocol::MessageContent::text(MessageBody::new("@alice tu viens ?").unwrap());
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    harness.message(
        ServerId(2),
        ServerMessage::MessageCreated { message: mention },
    );
    harness.intent(Intent::OpenHome);
    let entry = busy(&harness).mentions.remove(0);
    assert_eq!(entry.place, "Deux · #discussion");
    assert_eq!(entry.monogram, Monogram::of("bob"));
    assert_eq!(
        entry.message,
        Some(MentionMessageView {
            author: "bob".to_owned(),
            author_card: CardTarget::new(ServerId(2), user(BOB)),
            time: "27/11/2026 13:05".to_owned(),
            text: vec![ExcerptPart {
                text: "@alice tu viens ?".to_owned(),
                look: ExcerptLook::Text,
            }],
        })
    );
    harness.intent(Intent::OpenHomeChannel(ServerId(2), channel(DISCUSSION)));
    let server = harness.server_view();
    assert_eq!(server.id, ServerId(2));
    let shown = server
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.selected)
        .map(|item| item.id.get());
    assert_eq!(shown, Some(DISCUSSION));
    // An unknown room opens the server, on its usual channel.
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::OpenHomeChannel(ServerId(1), channel(99)));
    assert_eq!(harness.server_view().id, ServerId(1));
}
