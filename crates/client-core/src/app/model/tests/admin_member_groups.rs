//! What the rows of the "Members" tab say (F584 to F586): an invisible
//! member, the last connection, a search, a rename, the end of a ban.

use std::time::Duration;

use disvoice_protocol::{BanExpiry, MemberEvent, Nickname, ProfileEvent, ServerMessage, Timestamp};

use super::admin::panel;
use super::admin_member_lists::{
    NOW, Shown, answer_all, asked, due, groups, ids, members_tab, never_came, row, search,
};
use super::photos::{arrive, avatar, fetches, key, picture};
use super::storage::{A, advance};
use super::{BOB, Harness, ME, user};
use crate::app::command::Asked;
use crate::app::member_lists::fake::{Server, banned, gone};
use crate::app::view::AdminMembersView;

/// F586: an invisible member out of voice and a member gone make the same
/// row, at the same place, with the same commands; only what names them
/// differs.
#[test]
fn an_invisible_member_is_a_member_gone() {
    // One left while the other went invisible: the server says the same.
    let shown = |leaving: u64| {
        let mut server = Server {
            offline: vec![gone(5, 10)],
            bans: Vec::new(),
        };
        let mut harness = members_tab(&server);
        harness.arrives(8);
        harness.arrives(9);
        let left = harness.leaves(leaving);
        server.offline.push(gone(leaving, NOW));
        answer_all(&mut harness, left, &server);
        let commands = due(&mut harness);
        answer_all(&mut harness, commands, &server);
        let place = groups(&harness).2.iter().position(|id| *id == leaving);
        let mut row = row(&harness, leaving);
        assert_eq!(row.seen.as_deref(), Some("à l'instant"));
        let commands = row.commands.as_mut().unwrap();
        assert_eq!(commands.kick, None);
        let named = format!("{row:?}");
        (place, named.replace(&leaving.to_string(), "x"))
    };
    let (gone, invisible) = (shown(8), shown(9));
    assert_eq!(gone.0, Some(0));
    assert_eq!(gone.0, invisible.0);
    // The tint of the initials comes from the nickname.
    let plain = |text: &str| {
        let start = text.find("monogram").unwrap();
        let end = text.find("photo").unwrap();
        format!("{}{}", &text[..start], &text[end..])
    };
    assert_eq!(plain(&gone.1), plain(&invisible.1));
}

/// F586, D53: invisible, they are "Online" as long as they are in voice, and
/// can be kicked; out of it, offline again.
#[test]
fn an_invisible_member_in_voice_is_online() {
    let mut server = Server {
        offline: vec![gone(5, 10), gone(6, 20)],
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let before = row(&harness, 5);
    harness.arrives(5);
    assert_eq!(groups(&harness).2, [6]);
    let in_voice = row(&harness, 5);
    assert!(in_voice.commands.unwrap().kick.is_some());
    assert_eq!(in_voice.seen, None);
    server.offline.remove(0);
    let commands = due(&mut harness);
    answer_all(&mut harness, commands, &server);
    // The date is the one of before: nothing tells the voice.
    server.offline.push(gone(5, 10));
    harness.leaves(5);
    let commands = due(&mut harness);
    answer_all(&mut harness, commands, &server);
    assert_eq!(groups(&harness).2, [6, 5]);
    assert_eq!(row(&harness, 5), before);
}

/// F586, D60: the last connection gets older by itself; unknown, nothing is
/// shown.
#[test]
fn the_last_connection_in_words() {
    let mut unknown = gone(6, 0);
    unknown.last_seen = None;
    let server = Server {
        offline: vec![gone(5, NOW), unknown],
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let seen = |harness: &Harness, id| row(harness, id).seen;
    assert_eq!(seen(&harness, 5).as_deref(), Some("à l'instant"));
    assert_eq!(seen(&harness, 6), None);
    assert_eq!(due(&mut harness).len(), 0);
    assert_eq!(seen(&harness, 5).as_deref(), Some("il y a 1 minute"));
    advance(&mut harness, Duration::from_secs(3 * 86_400));
    assert_eq!(seen(&harness, 5).as_deref(), Some("il y a 3 jours"));
}

/// F584: the search filters the three groups with one rule, a letter being
/// enough, and the numbers are those of the results; the cross empties it.
#[test]
fn a_search_filters_the_three_groups() {
    let server = Server {
        offline: vec![gone(5, 10), gone(52, 20), gone(6, 30)],
        bans: vec![banned(53, 1, BanExpiry::Permanent), never_came(0xab)],
    };
    let mut harness = members_tab(&server);
    assert_eq!(panel(&harness).members.search.clear, None);
    let commands = search(&mut harness, "m5");
    // The rows at hand that answer stay, without a number.
    assert_eq!(groups(&harness).2, [52, 5]);
    advance(&mut harness, Duration::from_secs(1));
    let late = harness.model.settle_member_lists(&harness.states);
    let commands = [commands, late].concat();
    answer_all(&mut harness, commands, &server);
    let titles = ["En ligne · 0", "Hors ligne · 2", "Bannis · 1"];
    assert_eq!(groups(&harness).0, titles);
    // By the start of a key: only who never came.
    let shown = |harness: &mut Harness, text: &str| -> AdminMembersView {
        let mut commands = search(harness, text);
        if asked(&commands).is_none() {
            commands = due(harness);
        }
        answer_all(harness, commands, &server);
        panel(harness).members
    };
    let by_key = shown(&mut harness, "abab");
    assert_eq!(by_key.banned.unwrap().rows.len(), 1);
    assert_eq!(by_key.offline.note, None);
    let nobody = shown(&mut harness, "zz");
    assert_eq!(nobody.banned, None);
    assert_eq!(
        nobody.offline.note.as_deref(),
        Some("Aucun membre ne correspond.")
    );
    let one_letter = shown(&mut harness, "b");
    assert_eq!(ids(&one_letter.online.rows), [BOB]);
    let clear = one_letter.search.clear.expect("a cross").intent;
    harness.intent(clear);
    assert_eq!(panel(&harness).members.search.field.text, "");
    assert_eq!(ids(&panel(&harness).members.online.rows), [ME, BOB]);
}

/// F584: a rename shows at once, offline and banned alike.
#[test]
fn a_rename_shows_at_once() {
    let server = Server {
        offline: vec![gone(5, 10)],
        bans: vec![banned(7, 3, BanExpiry::Permanent)],
    };
    let mut harness = members_tab(&server);
    for id in [5, 7] {
        let event = ProfileEvent::NicknameChanged {
            user_id: user(id),
            nickname: Nickname::new("zoé").unwrap(),
        };
        let commands = harness.message(A, ServerMessage::Profile(event));
        assert_eq!(asked(&commands), None, "nothing to read again");
    }
    assert_eq!(row(&harness, 5).name.text, "zoé");
    assert_eq!(panel(&harness).members.banned.unwrap().rows[0].name, "zoé");
}

/// F585: the end of a ban is shown, and reads the lists again when it passes.
#[test]
fn the_end_of_a_ban_empties_its_row() {
    let end = NOW * 60_000 + 30_000;
    let until = BanExpiry::Until {
        at: Timestamp(i64::try_from(end).unwrap()),
    };
    let mut server = Server {
        offline: Vec::new(),
        bans: vec![banned(7, 3, until)],
    };
    let mut harness = members_tab(&server);
    let shown = panel(&harness).members.banned.unwrap();
    assert!(shown.rows[0].until.starts_with("Jusqu'au "), "{shown:?}");
    assert_eq!(
        harness.model.members_due_in(),
        Some(Duration::from_secs(30))
    );
    server.offline = vec![gone(7, 1)];
    server.bans.clear();
    let commands = due(&mut harness);
    assert_eq!(answer_all(&mut harness, commands, &server), 2);
    assert_eq!(panel(&harness).members.banned, None);
    assert_eq!(groups(&harness).2, [7]);
}

/// F585, F300: the pictures of the rows are fetched as their page comes,
/// offline and banned alike, then shown.
#[test]
fn the_pictures_of_the_rows_are_fetched() {
    let mut server = Server {
        offline: vec![gone(5, 10)],
        bans: vec![banned(7, 3, BanExpiry::Permanent)],
    };
    let mut harness = members_tab(&server);
    server.offline[0].avatar = Some(avatar("p5"));
    server.bans[0].member.as_mut().unwrap().avatar = Some(avatar("p7"));
    advance(&mut harness, Duration::from_secs(1));
    let moved = ServerMessage::Members(MemberEvent::MembersChanged);
    let mut commands = harness.message(A, moved);
    let mut fetched = Vec::new();
    while let Some((ticket, request)) = asked(&commands) {
        let answer = Ok(ServerMessage::Members(server.reply(&request)));
        let asking = Asked::AdminMembers(ticket);
        commands = harness
            .model
            .reply_arrived(A, (asking, answer), &harness.states);
        fetched.extend(fetches(&commands));
    }
    assert_eq!(fetched, ["p5", "p7"]);
    for id in ["p5", "p7"] {
        arrive(&mut harness, id, picture(8, 8));
    }
    assert_eq!(row(&harness, 5).photo, Some(key("p5")));
    let bans = panel(&harness).members.banned.unwrap().rows;
    assert_eq!(bans[0].photo, Some(key("p7")));
}
