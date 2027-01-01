//! What someone without « Voir les membres et leur écrire » is shown (F321,
//! F375, F378, F602, F603): conversations to read only, nobody to write to, the
//! people the server tells of; the right lost, then found again.

use crate::state::Role;
use disvoice_protocol::{
    Conversation, ErrorCode, MessageReaction, OwnReaction, ReactionCount, ServerMessage,
    ServerRight,
};

use super::attach::notice;
use super::direct::groups::{GROUP, our_group};
use super::direct::{BOB_PLACE, SERVER, listed, open, place, with_bob};
use super::member_card::{card, fetched, open_card, profile, reply};
use super::message_menu::offered;
use super::reactions::{emoji, react, requests};
use super::{BOB, Harness, ME, message_id, user, welcome};
use crate::app::EditTarget;
use crate::app::command::Asked;
use crate::app::intent::{
    CardAnchor, CardTarget, DirectIntent, Field, FriendsIntent, GestureIntent, Intent, ReactIntent,
};
use crate::app::view::MessageAction::{CopyText, Delete, React, Reply, Unpin};
use crate::app::view::{ChatView, MainView, ModalView};
use crate::servers::{RequestError, ServerEventKind};
use crate::state::ServerState;
use crate::state::conversations::fixtures::said;
use crate::state::role::fixtures::{roles_with, told};
use disvoice_protocol::{History, HistoryState, PinState, PinnedMessages};

const NO_PRIVATE: &str = "Vous ne pouvez pas écrire en privé sur ce serveur.";

/// The server now lets me do this; my view is given again when I lose or gain
/// the members (X245): `seen` are those it tells of.
fn rights(harness: &mut Harness, rights: &[ServerRight], seen: &[u64]) {
    let old = &harness.states.servers[&SERVER];
    let mut snapshot = welcome("Chez nous", Role::Member).server;
    snapshot.channels = old.channels().to_vec();
    snapshot.roles = roles_with(rights);
    snapshot
        .users
        .retain(|online| seen.contains(&online.user_id.get()));
    let in_voice = seen.contains(&BOB);
    snapshot.voice_states.retain(|_| in_voice);
    harness.message(SERVER, told(roles_with(rights)));
    harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
}

fn chat(harness: &Harness) -> ChatView {
    harness.server_view().chat().cloned().expect("shown")
}

fn closed(harness: &Harness) -> Option<String> {
    chat(harness).closed.map(|closed| closed.text)
}

/// This conversation shown, with a pinned message of bob which I reacted to,
/// and one of mine.
fn in_conversation(id: u64, conversation: Conversation) -> Harness {
    let mut harness = listed(vec![conversation]);
    open(&mut harness, id);
    history(&mut harness, id);
    harness
}

fn history(harness: &mut Harness, id: u64) {
    let mut his = said(70, id, (BOB, "bob"), 3_000);
    his.pin = PinState::Pinned;
    let mine = said(71, id, (ME, "alice"), 3_001);
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: place(id),
            messages: vec![mine, his],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: vec![MessageReaction {
                message_id: message_id(70),
                emoji: emoji("👍"),
                count: ReactionCount(1),
                own: OwnReaction::Reacted,
            }],
            pins: PinnedMessages::default(),
        }),
    );
}

/// F603: with one person as in a group, the right lost leaves the conversation
/// to read, my draft kept; what removes mine stays. Found again, all returns.
#[test]
fn a_conversation_is_read_only_then_opens_again() {
    for (id, conversation) in [(BOB_PLACE, with_bob(2_000, false)), (GROUP, our_group(BOB))] {
        let mut harness = in_conversation(id, conversation);
        harness.intent(Intent::Edit(Field::Composer, "presque".into()));
        assert_eq!(closed(&harness), None);
        assert!(offered(&mut harness, 70).contains(&Unpin));

        rights(&mut harness, &[], &[ME]);
        assert_eq!(chat(&harness).id, place(id), "still shown");
        history(&mut harness, id);
        assert_eq!(closed(&harness).as_deref(), Some(NO_PRIVATE));
        assert_eq!(offered(&mut harness, 70), [CopyText]);
        assert_eq!(offered(&mut harness, 71), [CopyText, Delete]);
        assert!(harness.intent(Intent::SendDraft).is_empty());
        let mine = ReactIntent::Toggle(message_id(70), emoji("👍"));
        assert_eq!(requests(&react(&mut harness, mine)).len(), 1);

        rights(&mut harness, &[ServerRight::SeeMembers], &[ME, BOB]);
        history(&mut harness, id);
        assert_eq!(closed(&harness), None);
        assert_eq!(chat(&harness).composer.draft.text, "presque");
        let again = offered(&mut harness, 70);
        assert!([React, Reply, Unpin].iter().all(|a| again.contains(a)));
    }
}

/// F321, F603, X247: no « + », and the group I manage is only left; the picker
/// open for it closes.
#[test]
fn nobody_to_write_to_and_no_group_to_manage() {
    let mut harness = in_conversation(GROUP, our_group(ME));
    let plus = |harness: &Harness| harness.server_view().direct.expect("section").new;
    let add = |harness: &Harness| chat(harness).group.expect("a group").add;
    assert!(plus(&harness).is_some() && add(&harness).is_some());
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::MemberPicker(_))
    ));

    rights(&mut harness, &[], &[ME]);
    assert!(harness.view().modal.is_none());
    assert!(plus(&harness).is_none() && add(&harness).is_none());
    assert_eq!(harness.server_view().direct.unwrap().rows.len(), 1);
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    assert!(harness.view().modal.is_none());
    harness.intent(Intent::Direct(DirectIntent::Leave(place(GROUP))));
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::LeaveGroup(_))
    ));

    rights(&mut harness, &[ServerRight::SeeMembers], &[ME, BOB]);
    assert!(plus(&harness).is_some() && add(&harness).is_some());
}

/// F375: « Amis en ligne » of this server disappears, and a click that was on
/// its way opens nothing.
#[test]
fn no_friends_online_without_the_members() {
    let mut harness = listed(Vec::new());
    let friends = |harness: &mut Harness| {
        harness.intent(Intent::OpenHome);
        match harness.view().main {
            MainView::Home(home) => home.friends.is_some(),
            other => panic!("home expected: {other:?}"),
        }
    };
    assert!(friends(&mut harness));
    rights(&mut harness, &[], &[ME, BOB]);
    assert!(!friends(&mut harness));
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    let target = CardTarget::new(SERVER, user(BOB));
    let click = Intent::Friends(FriendsIntent::Open(target, anchor));
    assert!(harness.intent(click).is_empty());
}

/// The server answers, or keeps, the profile that the card of bob asks for.
fn answers(harness: &mut Harness, ticket: u64, told: bool) {
    if told {
        reply(harness, ticket, profile(BOB, "bob"));
    } else {
        let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
        let answer = (Asked::Profile(ticket), refused);
        harness.model.reply_arrived(SERVER, answer, &harness.states);
    }
}

/// F602, F309, F378: the client shows whom the server tells of: an admin with
/// their card, even offline, without « Envoyer un message privé ».
#[test]
fn a_visitor_opens_the_card_of_an_admin() {
    let mut harness = listed(Vec::new());
    rights(&mut harness, &[], &[ME, BOB]);
    let ticket = fetched(&harness.intent(open_card(BOB)), BOB).expect("asked");
    answers(&mut harness, ticket, true);
    assert!(card(&harness).direct.is_none());
    let gone = ServerMessage::UserDisconnected { user_id: user(BOB) };
    let again = harness.message(SERVER, gone);
    answers(&mut harness, fetched(&again, BOB).expect("asked"), true);
    assert_eq!(card(&harness).user, user(BOB), "stays, offline");
    harness.intent(Intent::Cancel);
    let ticket = fetched(&harness.intent(open_card(BOB)), BOB).expect("asked");
    answers(&mut harness, ticket, true);
    assert!(!card(&harness).facts.is_empty());
}

/// F607, X207: with the right, the card of an author; without it, the server
/// refuses and there is no card left, nor one to open.
#[test]
fn the_author_of_a_message_has_no_card() {
    let mut harness = listed(Vec::new());
    let ticket = fetched(&harness.intent(open_card(BOB)), BOB).expect("asked");
    answers(&mut harness, ticket, true);
    rights(&mut harness, &[], &[ME]);
    for _ in 0..2 {
        let commands = harness.intent(open_card(BOB));
        let ticket = fetched(&commands, BOB).expect("asked");
        answers(&mut harness, ticket, false);
        assert!(harness.view().modal.is_none());
        assert_eq!(notice(&harness), None);
    }
}

/// F602, F603, X244: someone met in a voice channel has a card to turn their
/// volume, a correspondent one to block them, without an error for the profile
/// that the server keeps.
#[test]
fn a_profile_kept_by_the_server_is_not_an_error() {
    let met = [
        (Vec::new(), vec![ME, BOB]),
        (vec![with_bob(2_000, false)], vec![ME]),
    ];
    for (conversations, seen) in met {
        let mut harness = listed(conversations);
        rights(&mut harness, &[], &seen);
        let commands = harness.intent(open_card(BOB));
        assert!(card(&harness).loading.is_some());
        answers(&mut harness, fetched(&commands, BOB).expect("asked"), false);
        let shown = card(&harness);
        assert_eq!((shown.user, shown.loading), (user(BOB), None));
        assert!(shown.block.is_some());
    }
}

/// F311, F603: after a cut, my conversations come later than the refusal: the
/// card of a correspondent stays.
#[test]
fn the_card_of_a_correspondent_stays_after_a_cut() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    rights(&mut harness, &[], &[ME]);
    harness.intent(open_card(BOB));
    let mut welcome = welcome("Chez nous", Role::Member);
    welcome.server.roles = roles_with(&[]);
    welcome
        .server
        .users
        .retain(|online| online.user_id == user(ME));
    welcome.server.voice_states.clear();
    let again = ServerState::from_welcome(&welcome);
    harness.states.servers.insert(SERVER, again);
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    answers(&mut harness, fetched(&commands, BOB).expect("asked"), false);
    assert_eq!(card(&harness).user, user(BOB));
}

/// F603, X247: the name of my group that I was changing is given up with the
/// right.
#[test]
fn the_name_of_my_group_is_given_up() {
    let mut harness = in_conversation(GROUP, our_group(ME));
    let target = EditTarget::Group(SERVER, place(GROUP));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    assert!(harness.model.gestures.edit.is_some());
    rights(&mut harness, &[], &[ME]);
    assert!(harness.model.gestures.edit.is_none());
    let said = "Vous ne pouvez plus changer le nom de ce groupe : rien n'a été enregistré.";
    assert_eq!(notice(&harness).as_deref(), Some(said));
}

/// F603: what the right took stays the same place after a reconnection as a
/// visitor: the conversation opens, to read.
#[test]
fn a_visitor_from_the_start_reads_what_is_written_to_them() {
    let mut harness = listed(vec![with_bob(2_000, true)]);
    rights(&mut harness, &[], &[ME]);
    open(&mut harness, BOB_PLACE);
    assert_eq!(closed(&harness).as_deref(), Some(NO_PRIVATE));
}
