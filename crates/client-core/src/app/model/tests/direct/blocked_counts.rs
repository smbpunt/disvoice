//! A member I blocked writes in our group (F337, F338): no unread, no
//! badge, no sound, no "Talking about you"; in a channel nothing changes.

use disvoice_protocol::{ChannelId, MentionSet, MentionedUsers, ServerMessage, UserId};

use super::super::alerts::cues;
use super::super::home::{busy, home};
use super::super::{BOB, DISCUSSION, Harness, ME, message_id};
use super::blocking::answered;
use super::groups::{GROUP, our_group};
use super::{SERVER, listed, place, said};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::view::HomePage;
use crate::audio::CueKind;
use crate::desktop::Badge;
use crate::state::DirectChoice;

const CARL: u64 = 3;

/// Our group listed, everything read, bob blocked, on the home.
fn bob_blocked_in_group() -> Harness {
    let mut harness = listed(vec![our_group(ME)]);
    let state = harness.states.servers.get_mut(&SERVER).unwrap();
    state.mark_read(ChannelId::new(DISCUSSION).unwrap(), message_id(1_000));
    answered(
        &mut harness,
        DirectChoice::Block(UserId::new(BOB).unwrap()),
        Ok(()),
    );
    harness.intent(Intent::OpenHome);
    harness
}

/// Message `id` of `author` in `place`, naming me.
fn naming_me(id: u64, place: u64, author: (u64, &str)) -> ServerMessage {
    let mut message = said(id, place, author, 3_000 + id as i64);
    message.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![UserId::new(ME).unwrap()]).unwrap(),
    };
    ServerMessage::MessageCreated { message }
}

fn mention_cue(commands: &[Command]) -> bool {
    cues(commands).contains(&CueKind::Mention)
}

/// The "Direct message" sound: that of any warning message of a
/// conversation (F360).
fn direct_cue(commands: &[Command]) -> bool {
    cues(commands).contains(&CueKind::DirectMessage)
}

/// F337: bob's message naming me in the group: the home stays calm, the
/// card, the app badge and the sound stay silent.
#[test]
fn a_blocked_members_message_counts_nowhere() {
    let mut harness = bob_blocked_in_group();
    let commands = harness.message(SERVER, naming_me(90, GROUP, (BOB, "bob")));
    assert!(cues(&commands).is_empty(), "no sound");
    assert!(matches!(home(&harness).page, HomePage::Calm(_)));
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Nothing);
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(state.total_unread(), 0);
}

/// F337: carl's message counts, and "Talking about you" does not show
/// bob's that came after it.
#[test]
fn another_members_message_counts_but_not_bobs_excerpt() {
    let mut harness = bob_blocked_in_group();
    let commands = harness.message(SERVER, naming_me(90, GROUP, (CARL, "carl")));
    assert!(direct_cue(&commands));
    harness.message(SERVER, naming_me(91, GROUP, (BOB, "bob")));
    let page = busy(&harness);
    assert_eq!(page.cards[0].mentions.as_deref(), Some("1"));
    let entry = page
        .mentions
        .iter()
        .find(|entry| entry.channel == place(GROUP))
        .expect("the group");
    let author = entry
        .message
        .as_ref()
        .map(|message| message.author.as_str());
    assert_ne!(author, Some("bob"));
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Count(1));
}

/// F338: in a channel, bob's message naming me counts and sounds as
/// before.
#[test]
fn a_blocked_members_message_in_a_channel_is_unchanged() {
    let mut harness = bob_blocked_in_group();
    let commands = harness.message(SERVER, naming_me(92, DISCUSSION, (BOB, "bob")));
    assert!(mention_cue(&commands));
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(state.unread(ChannelId::new(DISCUSSION).unwrap()), 1);
}
