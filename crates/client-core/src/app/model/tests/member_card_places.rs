//! A member's card opened from every place of F308 inside a server: the
//! members list, the author in the thread, the pins and the results, a
//! mention, who reacted, the voice participants (channels column, call
//! view, watched share). Each place gives the card of its member, on its
//! server; an offline member has one too (F309); `@all` opens nothing.

use crate::state::Role;
use disvoice_protocol::{
    ChatMessage, ClientMessage, MentionSet, OwnReaction, ProfileRequest, ReactionCount, Reactor,
    ServerMessage, UserId,
};

use super::call::{call, in_call};
use super::mention_spans::{content, mentioning, span};
use super::pins::{DONE, SERVER, items as pinned, opened, shown, toggle};
use super::reactions::{POST, emoji, harness as reacted, react, reaction, reactions};
use super::search::{items as found, search};
use super::share_watch::{two_shares, watch};
use super::{ANNONCES, BOB, Harness, ME, SALON, channel, message, message_id, user};
use crate::app::command::Command;
use crate::app::intent::{
    CardAnchor, CardTarget, HoverSpot, Intent, MemberCardIntent, PointerMove, ReactIntent,
};
use crate::app::view::{Look, ModalView, Run};
use crate::servers::ServerId;

/// Never connected to this session: offline, known by their messages.
const CAROL: u64 = 7;

/// Clicks `target`: the server and the member of the `fetch_profile`
/// sent, if one is.
pub(super) fn click(harness: &mut Harness, target: CardTarget) -> Option<(ServerId, UserId)> {
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    let open = MemberCardIntent::Open(target, anchor);
    let commands = harness.intent(Intent::MemberCard(open));
    commands.iter().find_map(|command| match command {
        Command::Ask {
            server,
            message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id }),
            ..
        } => Some((*server, *user_id)),
        _ => None,
    })
}

/// Status line of the open card.
pub(super) fn card_status(harness: &Harness) -> String {
    match harness.view().modal {
        Some(ModalView::MemberCard(card)) => card.status_label,
        other => panic!("card expected, got {other:?}"),
    }
}

/// Clickable pieces of message `id`: the text and the card each opens.
fn cards_in(harness: &Harness, id: u64) -> Vec<(String, CardTarget)> {
    shown(harness, id)
        .text
        .runs()
        .filter_map(|run: &Run| match run.look {
            Look::Member { card, .. } => Some((run.text.clone(), card)),
            Look::Text(_) | Look::Everyone(_) | Look::Code | Look::Link(_) | Look::Hidden(_) => {
                None
            }
        })
        .collect()
}

/// Message `id` of carol, offline, in "annonces".
fn from_carol(id: u64) -> ChatMessage {
    let mut written = message(id, ANNONCES, CAROL);
    written.author_nickname = disvoice_protocol::Nickname::new("carol").unwrap();
    written
}

/// F306, F308: a member of the list opens their own card.
#[test]
fn the_members_list_opens_the_card_of_its_member() {
    let mut harness = opened(Role::Member);
    let members = harness.server_view().members.members;
    let bob = members.iter().find(|member| member.user == user(BOB));
    let target = bob.expect("bob in the list").card;
    assert_eq!(click(&mut harness, target), Some((SERVER, user(BOB))));
    assert_eq!(card_status(&harness), "En ligne");
}

/// F308, F309: the avatar and the nickname of an author in the thread
/// open their card, also for an author offline, whose status says so.
#[test]
fn an_author_in_the_thread_opens_their_card_even_offline() {
    let mut harness = opened(Role::Member);
    let bob = shown(&harness, 190);
    assert_eq!(bob.author_monogram.initials, "BO");
    assert_eq!(
        click(&mut harness, bob.author_card),
        Some((SERVER, user(BOB)))
    );
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: from_carol(201),
        },
    );
    let carol = shown(&harness, 201).author_card;
    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    assert_eq!(click(&mut harness, carol), Some((SERVER, user(CAROL))));
    assert_eq!(card_status(&harness), "Hors ligne");
}

/// F308: the author of a pinned message and of a search result opens
/// their card.
#[test]
fn the_author_of_a_pin_or_a_result_opens_their_card() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, super::pins::pins(ANNONCES, &[190], DONE));
    let target = pinned(&harness)[0].author_card;
    assert_eq!(click(&mut harness, target), Some((SERVER, user(BOB))));
    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    search(&mut harness, "été");
    let result = ServerMessage::SearchResults {
        messages: vec![from_carol(160)],
        state: DONE,
    };
    harness.message(SERVER, result);
    let target = found(&harness)[0].author_card;
    assert_eq!(click(&mut harness, target), Some((SERVER, user(CAROL))));
}

/// F308, F309: a mention opens the card of its member, offline or not,
/// mentioned or only spanned (outside `mentions`, not highlighted).
#[test]
fn a_mention_opens_the_card_of_its_member_even_offline() {
    let mut harness = opened(Role::Member);
    let message = ChatMessage {
        content: content(
            "@bob et @carol",
            vec![span(0, 4, BOB, "bob"), span(8, 6, CAROL, "carol")],
        ),
        mentions: mentioning(&[CAROL]),
        ..message(201, ANNONCES, ME)
    };
    harness.message(SERVER, ServerMessage::MessageCreated { message });
    let cards = cards_in(&harness, 201);
    let names: Vec<&str> = cards.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(names, ["@bob", "@carol"]);
    // "@bob" is a span outside `mentions`: it opens his card all the same.
    assert_eq!(click(&mut harness, cards[0].1), Some((SERVER, user(BOB))));
    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    assert_eq!(click(&mut harness, cards[1].1), Some((SERVER, user(CAROL))));
    assert_eq!(card_status(&harness), "Hors ligne");
}

/// F308: `@all` is highlighted but opens nothing.
#[test]
fn everyone_opens_nothing() {
    let mut harness = opened(Role::Member);
    let message = ChatMessage {
        content: content("@tous ce soir", Vec::new()),
        mentions: MentionSet::Everyone,
        ..message(201, ANNONCES, BOB)
    };
    harness.message(SERVER, ServerMessage::MessageCreated { message });
    let looks: Vec<Look> = shown(&harness, 201)
        .text
        .runs()
        .map(|run| run.look.clone())
        .collect();
    assert!(looks.iter().any(|look| matches!(look, Look::Everyone(_))));
    assert!(cards_in(&harness, 201).is_empty());
}

/// F208, F308: each nickname of "who reacted" opens its card, and the
/// tooltip closes: the card covers the pointer, whose leaving the
/// tooltip the open card would refuse.
#[test]
fn who_reacted_opens_each_card() {
    let mut harness = reacted(Role::Member, vec![reaction("👍", 3, OwnReaction::None)]);
    let hover = ReactIntent::Pointer(
        message_id(POST),
        emoji("👍"),
        HoverSpot::Chip,
        PointerMove::Entered,
    );
    react(&mut harness, hover);
    let users = [(BOB, "bob"), (CAROL, "carol")].map(|(id, name)| Reactor {
        user_id: user(id),
        nickname: disvoice_protocol::Nickname::new(name).unwrap(),
    });
    let answer = ServerMessage::Reactors {
        message_id: message_id(POST),
        emoji: emoji("👍"),
        users: users.to_vec(),
        total: ReactionCount(3),
    };
    harness.message(SERVER, answer);
    let chips = reactions(&harness).chips;
    let tip = chips[0].tip.clone().expect("open tooltip");
    assert_eq!(tip.text, "bob, carol et 1 autre");
    let named: Vec<&str> = tip
        .people
        .iter()
        .map(|(range, _)| &tip.text[range.clone()])
        .collect();
    assert_eq!(named, ["bob", "carol"]);
    assert_eq!(
        click(&mut harness, tip.people[1].1),
        Some((SERVER, user(CAROL)))
    );
    assert_eq!(reactions(&harness).chips[0].tip, None);
    harness.intent(Intent::DismissOutside);
    assert_eq!(reactions(&harness).chips[0].tip, None);
}

/// F308: a participant opens their card from the channels column and
/// from the call view.
#[test]
fn a_voice_participant_opens_their_card() {
    let mut harness = in_call();
    let item = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("voice room");
    let bob = item.participants.iter().find(|face| face.user == user(BOB));
    let target = bob.expect("bob in the room").card;
    assert_eq!(click(&mut harness, target), Some((SERVER, user(BOB))));
    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    let participants = call(&harness).expect("call view").participants;
    let bob = participants.iter().find(|face| face.user == user(BOB));
    let target = bob.expect("bob in the call").card;
    assert_eq!(click(&mut harness, target), Some((SERVER, user(BOB))));
}

/// F185, F308: under a watched share, the small participants open their
/// card.
#[test]
fn a_participant_under_a_watched_share_opens_their_card() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let participants = call(&harness).expect("call view").participants;
    let bob = participants.iter().find(|face| face.user == user(BOB));
    let target = bob.expect("bob under the share").card;
    let server = harness.server_view().id;
    assert_eq!(click(&mut harness, target), Some((server, user(BOB))));
}
