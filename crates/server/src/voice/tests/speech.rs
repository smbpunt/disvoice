//! The right to speak (F605, F607, F110), through the messages of the voice
//! task, without WebRTC client: who is told that someone only listens, what
//! ends with it, and how it stays apart from the cut of a moderator (F108).

use disvoice_protocol::{ChannelAction, PriorityEvent, PriorityState, ServerRight, SpeechRight};

use super::moderation::moved;
use super::rights::closed_to;
use super::*;
use crate::rights::RightsTable;
use crate::voice::MuteRevisions;

const START: SpeakingState = SpeakingState::Speaking;
const STOP: SpeakingState = SpeakingState::Silent;
const LISTEN: SpeechRight = SpeechRight::ListenOnly;
const SPEAK: SpeechRight = SpeechRight::Allowed;

/// User 1 is a member, the others admins; only the admins speak in channel 5,
/// the only one.
fn listening(revision: u64) -> Arc<RightsTable> {
    table_of(revision, &roles(&[1]), closed_to(&[ChannelAction::Speak]))
}

/// The same, where everyone speaks.
fn speaking(revision: u64) -> Arc<RightsTable> {
    table_of(revision, &roles(&[1]), closed_to(&[]))
}

fn right_changed(state: SpeechRight) -> ServerMessage {
    ServerMessage::SpeechRightChanged {
        user_id: user(1),
        channel_id: channel(5),
        state,
    }
}

fn said(state: SpeakingState) -> ServerMessage {
    ServerMessage::SpeakingChanged {
        user_id: user(1),
        channel_id: channel(5),
        state,
    }
}

/// Whether user 1 is muted, and may speak, as the snapshot says.
async fn state(voice: &VoiceHandle) -> (ServerMute, SpeechRight) {
    let states = voice.states().await.unwrap();
    let mine = states.iter().find(|state| state.user_id == user(1));
    let mine = mine.unwrap();
    (mine.server_mute, mine.speech)
}

/// F607: lost in the middle of a sentence, those who see the channel, in it or
/// not, learn it, and those present that the sentence is over; nothing starts
/// again until the right is back. A table that changes nothing says nothing.
#[tokio::test]
async fn a_right_lost_ends_the_sentence_until_it_is_back() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3]).await;
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    voice.speaking(who(1), START).await.unwrap();
    for inbox in &mut inboxes {
        received(&hub, inbox).await;
    }

    voice.follow(listening(2)).await;
    voice.follow(listening(3)).await;
    for state in [START, STOP] {
        let refused = voice.speaking(who(1), state).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden), "{state:?}");
    }
    assert_eq!(state(&voice).await, (ServerMute::Unmuted, LISTEN));
    let present = [said(STOP), right_changed(LISTEN)];
    assert_eq!(received(&hub, &mut inboxes[0]).await, present);
    assert_eq!(received(&hub, &mut inboxes[1]).await, present);
    let outside = received(&hub, &mut inboxes[2]).await;
    assert_eq!(outside, [right_changed(LISTEN)]);

    voice.follow(speaking(4)).await;
    assert_eq!(state(&voice).await, (ServerMute::Unmuted, SPEAK));
    let heard = received(&hub, &mut inboxes[1]).await;
    assert_eq!(heard, [right_changed(SPEAK)], "silent until they speak");
    voice.speaking(who(1), START).await.unwrap();
    assert_eq!(received(&hub, &mut inboxes[1]).await, [said(START)]);
}

/// F108, F605: the cut of a moderator and the right to speak are apart: one
/// found again does not give the other back.
#[tokio::test]
async fn the_cut_and_the_right_are_lifted_apart() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    join(&voice, 1, 5).await;
    let revisions = MuteRevisions::default();
    let mute = |state| Moderation::Mute(user(1), state, revisions.next());
    let speaks = || voice.speaking(who(1), START);

    voice.moderate(mute(ServerMute::Muted)).await.unwrap();
    voice.follow(listening(2)).await;
    assert_eq!(state(&voice).await, (ServerMute::Muted, LISTEN));
    voice.follow(speaking(3)).await;
    assert_eq!(state(&voice).await, (ServerMute::Muted, SPEAK));
    assert_eq!(speaks().await, Err(ErrorCode::InvalidState), "still cut");

    voice.follow(listening(4)).await;
    voice.moderate(mute(ServerMute::Unmuted)).await.unwrap();
    assert_eq!(state(&voice).await, (ServerMute::Unmuted, LISTEN));
    assert_eq!(speaks().await, Err(ErrorCode::Forbidden), "still listening");
    voice.follow(speaking(5)).await;
    assert_eq!(speaks().await, Ok(()));
}

/// F605: entering without the right is entering to listen, which the arrival
/// says to everyone.
#[tokio::test]
async fn an_arrival_says_who_only_listens() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    voice.follow(listening(2)).await;
    for (id, speech) in [(1, LISTEN), (2, SPEAK)] {
        join(&voice, id, 5).await;
        let joined = ServerMessage::VoiceJoined {
            user_id: user(id),
            channel_id: channel(5),
            server_mute: ServerMute::Unmuted,
            self_voice: SelfVoice::Open,
            speech,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        };
        assert_eq!(next_voice(&mut inboxes[1]).await, joined);
    }
    let refused = voice.speaking(who(1), START).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
}

/// Channel 5 as in [`listening`]; in 7, that only the admins see, only they
/// speak too, or `seen` by everyone.
fn with_backstage(revision: u64, seen: bool) -> Arc<RightsTable> {
    let mut lists = vec![(ChannelAction::Speak, &[][..])];
    if !seen {
        lists.push((ChannelAction::View, &[]));
    }
    let backstage = fixtures::channel(7, ChannelType::Voice, fixtures::lists(&lists));
    let hall = fixtures::lists(&[(ChannelAction::Speak, &[])]);
    let hall = fixtures::channel(5, ChannelType::Voice, hall);
    table_of(
        revision,
        &roles(&[1]),
        fixtures::open_layout(vec![hall, backstage]),
    )
}

/// F110, D80: moved where they see nothing and may not speak, they speak for
/// the passage, whatever changes meanwhile; elsewhere, they listen again.
#[tokio::test]
async fn a_guest_speaks_for_the_passage_only() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    voice.follow(with_backstage(2, false)).await;
    join(&voice, 1, 5).await;
    assert_eq!(state(&voice).await.1, LISTEN);
    voice.moderate(moved(1, 7)).await.unwrap();
    assert_eq!(state(&voice).await.1, SPEAK);
    assert_eq!(voice.speaking(who(1), START).await, Ok(()));
    for (revision, seen) in [(3, false), (4, true), (5, false)] {
        voice.follow(with_backstage(revision, seen)).await;
        assert_eq!(state(&voice).await.1, SPEAK, "{seen}");
    }
    voice.moderate(moved(1, 5)).await.unwrap();
    assert_eq!(state(&voice).await.1, LISTEN);
    let refused = voice.speaking(who(1), START).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
}

/// D80: a cut is stronger than the passage.
#[tokio::test]
async fn a_muted_guest_stays_cut() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    voice.follow(with_backstage(2, false)).await;
    join(&voice, 1, 5).await;
    let mute = Moderation::Mute(user(1), ServerMute::Muted, MuteRevisions::default().next());
    voice.moderate(mute).await.unwrap();
    voice.moderate(moved(1, 7)).await.unwrap();
    assert_eq!(state(&voice).await, (ServerMute::Muted, SPEAK));
    let refused = voice.speaking(who(1), START).await;
    assert_eq!(refused, Err(ErrorCode::InvalidState));
}

/// Users 1 to 3 moderate the voice; only the members of `speakers` speak in
/// channel 5.
fn moderators(revision: u64, speakers: &[u64]) -> Arc<RightsTable> {
    let own = fixtures::lists(&[(ChannelAction::Speak, speakers)]);
    let layout = fixtures::open_layout(vec![fixtures::channel(5, ChannelType::Voice, own)]);
    let ranks: Vec<_> = (1..=3)
        .map(|id| (id, Rank::With(ServerRight::ModerateVoice)))
        .collect();
    table_of(revision, &ranks, layout)
}

/// F429: the priority needs the right to speak: it ends with it, and is not
/// taken again without it.
#[tokio::test]
async fn the_priority_ends_with_the_right_to_speak() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1]).await;
    let everyone = crate::rights::fixtures::EVERYONE;
    voice.follow(moderators(2, &[everyone])).await;
    join(&voice, 1, 5).await;
    let take = || voice.priority(who(1), PriorityState::Priority);
    assert_eq!(take().await, Ok(()));
    voice.follow(moderators(3, &[])).await;
    assert_eq!(take().await, Err(ErrorCode::Forbidden));
    let heard = received(&hub, &mut inboxes[0]).await;
    let priorities = heard.into_iter().filter_map(|message| match message {
        ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged { state, .. }) => Some(state),
        _ => None,
    });
    let expected = [PriorityState::Priority, PriorityState::Normal];
    assert_eq!(priorities.collect::<Vec<_>>(), expected);
    voice.follow(moderators(4, &[everyone])).await;
    assert_eq!(take().await, Ok(()));
}
