//! Groups in the list (F318, F320, F328, F333): their name, their
//! receipt, those who left.

use disvoice_protocol::{ConversationChange, MessageId, Nickname, Participant, UserId};

use super::fixtures::{group_of, participant, update_of};
use super::*;

const ME: u64 = 1;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn message(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

/// Me, then `others` (2, 3…) named as given, by arrival.
fn members(others: &[&str]) -> Vec<Participant> {
    let mut all = vec![participant(ME, "me")];
    all.extend(
        others
            .iter()
            .zip(2..)
            .map(|(nickname, id)| participant(id, nickname)),
    );
    all
}

fn listed(participants: Vec<Participant>, name: Option<&str>) -> Conversations {
    let mut list = Conversations::default();
    list.entered(&group_of(20, participants, (user(ME), name)));
    list
}

fn title(list: &Conversations) -> String {
    list.get(ChannelId::new(20).unwrap())
        .unwrap()
        .title(user(ME))
}

/// F318: an unnamed group is named by the others in their order of
/// arrival, for 2, 3 and 10 participants (10 is the most a group holds);
/// a named group by its name.
#[test]
fn a_group_is_named_by_the_others_or_by_its_name() {
    assert_eq!(title(&listed(members(&["Alice"]), None)), "Alice");
    assert_eq!(
        title(&listed(members(&["Alice", "Bob"]), None)),
        "Alice, Bob"
    );
    let nine = [
        "ann", "bea", "cid", "dan", "eve", "fay", "gus", "hal", "ivy",
    ];
    assert_eq!(
        title(&listed(members(&nine), None)),
        "ann, bea, cid, dan, eve, fay, gus, hal, ivy"
    );
    assert_eq!(
        title(&listed(members(&["Alice", "Bob"]), Some("Raid"))),
        "Raid"
    );
    assert_eq!(title(&listed(members(&[]), None)), "me", "alone");
}

/// F328: the receipt stands under the last of my messages someone read,
/// and moves on with the reading, never back.
#[test]
fn the_receipt_follows_the_reading() {
    let mut list = listed(members(&["Alice", "Bob"]), None);
    let place = ChannelId::new(20).unwrap();
    let mine = [message(5), message(7)];
    let receipt = |list: &Conversations| {
        let known = list.get(place).unwrap();
        known.receipt(user(ME), mine.into_iter()).map(|receipt| {
            let names: Vec<String> = receipt
                .readers
                .iter()
                .map(|reader| reader.nickname.to_string())
                .collect();
            (receipt.message.get(), names)
        })
    };
    assert_eq!(receipt(&list), None);
    list.read_receipt(place, user(2), message(5));
    assert_eq!(receipt(&list), Some((5, vec!["Alice".to_owned()])));
    list.read_receipt(place, user(3), message(9));
    assert_eq!(receipt(&list), Some((7, vec!["Bob".to_owned()])));
    list.read_receipt(place, user(2), message(7));
    list.read_receipt(place, user(2), message(6));
    assert_eq!(
        receipt(&list),
        Some((7, vec!["Alice".to_owned(), "Bob".to_owned()]))
    );
}

/// F320, F333: a participant who leaves keeps their nickname for the
/// line that says so, renamed since included; the name follows.
#[test]
fn who_left_is_remembered_by_nickname() {
    let all = members(&["Alice", "Bob"]);
    let conversation = group_of(20, all.clone(), (user(ME), None));
    let mut list = Conversations::default();
    list.entered(&conversation);
    let update = update_of(
        &conversation,
        all[..2].to_vec(),
        (user(ME), None),
        ConversationChange::Left { user_id: user(3) },
    );
    list.updated(&update);
    assert_eq!(title(&list), "Alice");
    assert_eq!(list.former(user(3)).map(Nickname::as_str), Some("Bob"));
    list.renamed(user(3), &Nickname::new("Robert").unwrap());
    assert_eq!(list.former(user(3)).map(Nickname::as_str), Some("Robert"));
    list.renamed(user(2), &Nickname::new("Alicia").unwrap());
    assert_eq!(title(&list), "Alicia");
}
