//! "Listen" end to end (F359): the sound is heard once, at the chosen
//! volume, everything switched off and in "Do not disturb": on the audio
//! chain in voice, alone on the output outside it; "Message" at half the
//! level (F360).

use disvoice_protocol::Status;

use super::Client;
use super::alerts::{heard_alone, heard_once, in_salon, server};
use super::presence::choose;
use crate::app::intent::{CueIntent, Intent};
use crate::audio::{CueCategory, CueKind};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn listen_is_heard_switched_off_and_in_do_not_disturb() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let mut sound = in_salon(&mut alice).await;
    choose(&alice, Status::DoNotDisturb);
    alice.send(Intent::OpenSettings);
    alice.send(Intent::Cues(CueIntent::ToggleAll));
    let messages = CueCategory::Messages;
    alice.send(Intent::Cues(CueIntent::ToggleCategory(messages)));
    alice.send(Intent::Cues(CueIntent::ToggleCue(CueKind::DirectMessage)));
    alice.send(Intent::Cues(CueIntent::Listen(CueKind::DirectMessage)));
    heard_once(&mut sound, CueKind::DirectMessage).await;
    alice.send(Intent::Cues(CueIntent::Listen(CueKind::Message)));
    heard_once(&mut sound, CueKind::Message).await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// F359: outside voice, with no audio chain running, "Listen" opens the
/// chosen output for the sound alone, arrival and departure included
/// (they do not wait for a chain), everything switched off.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn listen_is_heard_alone_outside_voice() {
    let alice = Client::launch().await;
    alice.send(Intent::Cues(CueIntent::ToggleAll));
    alice.send(Intent::Cues(CueIntent::ToggleCategory(
        CueCategory::VoiceMoves,
    )));
    for kind in [CueKind::Joined, CueKind::Left, CueKind::DirectMessage] {
        alice.send(Intent::Cues(CueIntent::Listen(kind)));
        assert_eq!(heard_alone(&alice).await, Some(kind));
    }
    alice.shutdown().await;
}
