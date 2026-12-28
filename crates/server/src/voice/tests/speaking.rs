//! Who speaks, through the messages of the voice task, without WebRTC client
//! (F25, F171): told to those present only, the arrivals included, in the
//! middle of a sentence too.

use super::*;
use crate::voice::MuteRevisions;

const START: SpeakingState = SpeakingState::Speaking;
const STOP: SpeakingState = SpeakingState::Silent;

fn changed(id: u64, channel_id: u64, state: SpeakingState) -> ServerMessage {
    ServerMessage::SpeakingChanged {
        user_id: user(id),
        channel_id: channel(channel_id),
        state,
    }
}

async fn speak(voice: &VoiceHandle, id: u64, state: SpeakingState) {
    voice.speaking(who(id), state).await.unwrap();
}

/// Only who speaks among these messages.
fn spoken(messages: Vec<ServerMessage>) -> Vec<ServerMessage> {
    messages
        .into_iter()
        .filter(|message| matches!(message, ServerMessage::SpeakingChanged { .. }))
        .collect()
}

/// F171: the start and the end reach those present, the speaker included,
/// and neither the other channels nor those outside voice; a request that
/// changes nothing is accepted and not told again.
#[tokio::test]
async fn changes_reach_those_present_once() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3, 4]).await;
    for (id, channel_id) in [(1, 5), (2, 5), (3, 6)] {
        join(&voice, id, channel_id).await;
    }
    for state in [STOP, START, START, STOP, STOP] {
        speak(&voice, 1, state).await;
    }
    for present in [0, 1] {
        let heard = spoken(received(&hub, &mut inboxes[present]).await);
        assert_eq!(heard, [changed(1, 5, START), changed(1, 5, STOP)]);
    }
    for absent in [2, 3] {
        let heard = received(&hub, &mut inboxes[absent]).await;
        assert!(heard.len() >= 3, "sees the arrivals: {heard:?}");
        assert!(spoken(heard).is_empty());
    }
}

/// F171: whoever arrives in the middle of a sentence learns who speaks there,
/// after their own `voice_joined`, and only there.
#[tokio::test]
async fn an_arrival_learns_who_speaks_after_its_seat() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3, 4]).await;
    for (id, channel_id) in [(1, 5), (2, 5), (3, 6)] {
        join(&voice, id, channel_id).await;
        speak(&voice, id, START).await;
    }
    speak(&voice, 2, STOP).await;
    received(&hub, &mut inboxes[3]).await;
    join(&voice, 4, 5).await;
    let heard = received(&hub, &mut inboxes[3]).await;
    assert!(
        matches!(heard[0], ServerMessage::VoiceJoined { user_id, .. } if user_id == user(4)),
        "{heard:?}"
    );
    assert_eq!(heard[1..], [changed(1, 5, START)]);
}

/// F171: speech ends with the seat. Gone, moved or back in the same channel,
/// nobody is told that they still speak; there, a new start is a change.
#[tokio::test]
async fn speech_never_follows_its_speaker() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3]).await;
    join(&voice, 1, 5).await;
    speak(&voice, 1, START).await;
    let order = Moderation::Move {
        user: user(1),
        channel: channel(6),
        guest: false,
    };
    voice.moderate(order).await.unwrap();
    for (arrived, channel_id) in [(2, 5), (3, 6)] {
        join(&voice, arrived, channel_id).await;
        let inbox = &mut inboxes[arrived as usize - 1];
        assert!(spoken(received(&hub, inbox).await).is_empty());
    }
    speak(&voice, 1, START).await;
    join(&voice, 1, 6).await;
    speak(&voice, 1, START).await;
    let heard = spoken(received(&hub, &mut inboxes[2]).await);
    assert_eq!(heard, [changed(1, 6, START), changed(1, 6, START)]);
    voice.leave(user(1), VoiceLeaveReason::Left).await.unwrap();
    join(&voice, 2, 6).await;
    assert!(spoken(received(&hub, &mut inboxes[1]).await).is_empty());
}

/// F108, F171: muted by an admin in the middle of a sentence, they are silent
/// for those present, once, and for whoever arrives afterwards.
#[tokio::test]
async fn a_mute_ends_the_sentence() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3]).await;
    let revisions = MuteRevisions::default();
    let mute = || Moderation::Mute(user(1), ServerMute::Muted, revisions.next());
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    speak(&voice, 1, START).await;
    voice.moderate(mute()).await.unwrap();
    voice.moderate(mute()).await.unwrap();
    let heard = spoken(received(&hub, &mut inboxes[1]).await);
    assert_eq!(heard, [changed(1, 5, START), changed(1, 5, STOP)]);
    join(&voice, 3, 5).await;
    assert!(spoken(received(&hub, &mut inboxes[2]).await).is_empty());
}

/// F140, F171: microphone or headset off, one no longer speaks, even if the
/// client forgets to say it.
#[tokio::test]
async fn a_microphone_off_ends_the_sentence() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2]).await;
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    for off in [SelfVoice::Muted, SelfVoice::Deafened] {
        voice.set_self_voice(who(1), SelfVoice::Open).await.unwrap();
        speak(&voice, 1, START).await;
        voice.set_self_voice(who(1), off).await.unwrap();
        speak(&voice, 1, STOP).await;
        let heard = spoken(received(&hub, &mut inboxes[1]).await);
        assert_eq!(heard, [changed(1, 5, START), changed(1, 5, STOP)]);
    }
}

/// F171: a session handed its whole state again is told who speaks in the
/// channel where it is; outside voice, nothing.
#[tokio::test]
async fn a_refreshed_session_is_told_again_who_speaks() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3]).await;
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    speak(&voice, 1, START).await;
    received(&hub, &mut inboxes[1]).await;
    for (reader, told) in [(2, vec![changed(1, 5, START)]), (3, Vec::new())] {
        voice.catch_up(user(reader)).await.unwrap();
        // The voice task handles its commands in order.
        voice.states().await.unwrap();
        let inbox = &mut inboxes[reader as usize - 1];
        assert_eq!(spoken(received(&hub, inbox).await), told, "{reader}");
    }
}

/// F74, F171: someone seated in a channel just hidden from them learns
/// nothing of who speaks there; invited, they do.
#[tokio::test]
async fn a_hidden_channel_tells_nothing_unless_invited() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2]).await;
    join(&voice, 1, 7).await;
    speak(&voice, 1, START).await;
    assert!(spoken(received(&hub, &mut inboxes[0]).await).is_empty());
    join(&voice, 2, 5).await;
    let order = Moderation::Move {
        user: user(2),
        channel: channel(7),
        guest: true,
    };
    voice.moderate(order).await.unwrap();
    let heard = spoken(received(&hub, &mut inboxes[1]).await);
    assert_eq!(heard, [changed(1, 7, START)]);
}
