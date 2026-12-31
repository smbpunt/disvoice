//! A message follows the identity of its author (F280): after a rename,
//! the thread, the quoted messages, the pinned list, the search
//! results, the home, the reply band and the "who reacted" tooltip
//! show the new nickname, even for what was read before the rename.

use crate::state::Role;
use disvoice_protocol::{
    MentionSet, MentionedUsers, MessageBody, Nickname, OwnReaction, ProfileEvent, ServerMessage,
};

use super::home::busy;
use super::pins::{DONE, SERVER, items as pinned_items, opened, pins, shown, toggle};
use super::reactions::{fetch, harness as reacting, react, reaction, requests};
use super::replies::{answer, created, reply, send_reply};
use super::search::{items as found_items, results, search};
use super::storage::{figures_asked, panel, preview_files, read_tab, refuse, storage_tab};
use super::welcome;
use super::{BOB, DISCUSSION, Harness, ME, message, message_id, user};
use crate::app::intent::{HoverSpot, Intent, PointerMove, ReactIntent, ReplyIntent};
use crate::app::model::storage::StorageAsk;
use crate::app::view::QuoteView;
use crate::servers::{RequestError, ServerEventKind, ServerId};
use crate::state::ServerState;

fn renamed(who: u64, text: &str) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::NicknameChanged {
        user_id: user(who),
        nickname: Nickname::new(text).unwrap(),
    })
}

fn quote_author(harness: &Harness, id: u64) -> Option<String> {
    match shown(harness, id).quote? {
        QuoteView::Available { author, .. } => Some(author),
        QuoteView::Unavailable => None,
    }
}

/// F280: the messages already shown and their quotes change without
/// reloading; a message read before the rename and received after it
/// shows the new nickname too.
#[test]
fn the_thread_and_its_quotes_follow_a_rename() {
    let mut harness = opened(Role::Member);
    created(&mut harness, reply(201, ME, 200, BOB, "question"));
    harness.message(SERVER, renamed(BOB, "Bobby"));
    assert_eq!(shown(&harness, 200).author, "Bobby");
    assert_eq!(quote_author(&harness, 201).as_deref(), Some("Bobby"));
    // Read before the rename, received after it (known server limit).
    created(&mut harness, message(202, super::ANNONCES, BOB));
    assert_eq!(shown(&harness, 202).author, "Bobby");
}

/// F280: the pinned list read before the rename shows the new nickname.
#[test]
fn the_pinned_list_follows_a_rename() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, renamed(BOB, "Bobby"));
    harness.message(SERVER, pins(super::ANNONCES, &[160], DONE));
    let authors: Vec<String> = pinned_items(&harness)
        .into_iter()
        .map(|item| item.author)
        .collect();
    assert_eq!(authors, ["Bobby"]);
}

/// F280: search results shown, then renamed: the new nickname.
#[test]
fn search_results_follow_a_rename() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160], DONE));
    assert_eq!(found_items(&harness)[0].author, "bob");
    harness.message(SERVER, renamed(BOB, "Bobby"));
    assert_eq!(found_items(&harness)[0].author, "Bobby");
}

/// F280: the mention shown on the home follows a rename.
#[test]
fn the_home_follows_a_rename() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mut mention = message(50, DISCUSSION, BOB);
    mention.content =
        disvoice_protocol::MessageContent::text(MessageBody::new("@alice tu viens ?").unwrap());
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    harness.message(
        ServerId(1),
        ServerMessage::MessageCreated { message: mention },
    );
    harness.message(ServerId(1), renamed(BOB, "Bobby"));
    harness.intent(Intent::OpenHome);
    let entry = busy(&harness).mentions.remove(0);
    assert_eq!(
        entry.message.map(|shown| shown.author).as_deref(),
        Some("Bobby")
    );
}

/// F280: the "Replying to {nickname}" band follows a rename.
#[test]
fn the_reply_band_follows_a_rename() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(200))));
    harness.message(SERVER, renamed(BOB, "Bobby"));
    assert_eq!(band(&harness), "Réponse à Bobby");
}

fn band(harness: &Harness) -> String {
    let band = super::pins::chat(harness).composer.reply.expect("band");
    band.label
}

/// F280: renamed while I was offline, the author of the band shows the
/// nickname of the new state; gone from it, the one kept on "Reply".
#[test]
fn the_reply_band_follows_a_rename_across_a_reconnection() {
    for (online, expected) in [(true, "Réponse à Bobby"), (false, "Réponse à bob")] {
        let mut harness = opened(Role::Member);
        harness.intent(Intent::Reply(ReplyIntent::Start(message_id(200))));
        let mut welcome = welcome("Un", Role::Member);
        welcome
            .server
            .users
            .retain(|known| online || known.user_id != user(BOB));
        for known in &mut welcome.server.users {
            if known.user_id == user(BOB) {
                known.nickname = Nickname::new("Bobby").unwrap();
            }
        }
        let state = ServerState::from_welcome(&welcome);
        harness.states.servers.insert(SERVER, state);
        harness.event(SERVER, ServerEventKind::Synchronized);
        assert_eq!(band(&harness), expected, "online: {online}");
    }
}

/// F280: a reply whose send failed gives its band back with the author's
/// current nickname.
#[test]
fn a_band_given_back_shows_the_current_nickname() {
    let mut harness = opened(Role::Member);
    let purpose = send_reply(&mut harness);
    harness.message(SERVER, renamed(BOB, "Bobby"));
    answer(&mut harness, purpose, RequestError::NotConnected);
    assert_eq!(band(&harness), "Réponse à Bobby");
}

/// F280: the open "who reacted" tooltip asks again after a rename.
#[test]
fn the_open_reactors_tooltip_asks_again_after_a_rename() {
    let mut harness = reacting(Role::Member, vec![reaction("👍", 1, OwnReaction::None)]);
    let enter = ReactIntent::Pointer(
        message_id(super::reactions::POST),
        super::reactions::emoji("👍"),
        HoverSpot::Chip,
        PointerMove::Entered,
    );
    assert_eq!(requests(&react(&mut harness, enter)), [fetch("👍")]);
    harness.message(
        SERVER,
        ServerMessage::Reactors {
            message_id: message_id(super::reactions::POST),
            emoji: super::reactions::emoji("👍"),
            users: vec![disvoice_protocol::Reactor {
                user_id: user(BOB),
                nickname: Nickname::new("bob").unwrap(),
            }],
            total: disvoice_protocol::ReactionCount(1),
        },
    );
    let commands = harness.message(SERVER, renamed(BOB, "Bobby"));
    assert_eq!(requests(&commands), [fetch("👍")]);
}

/// F280: the largest files of the "Storage" tab carry their author's
/// nickname without their identity: the tab reads its figures again.
#[test]
fn the_storage_tab_reads_again_after_a_rename() {
    let (mut harness, _) = storage_tab();
    let commands = harness.message(SERVER, renamed(BOB, "Bobby"));
    figures_asked(&commands);
}

/// F280: the figures read again after a rename leave the error shown.
#[test]
fn a_rename_keeps_the_storage_error_shown() {
    let mut harness = read_tab();
    let number = preview_files(&mut harness);
    refuse(
        &mut harness,
        StorageAsk::Preview(number),
        RequestError::NotConnected,
    );
    let error = panel(&harness).error;
    assert!(error.is_some());
    let commands = harness.message(SERVER, renamed(BOB, "Bobby"));
    figures_asked(&commands);
    assert_eq!(panel(&harness).error, error);
}
