//! Global shortcuts end to end (F145): Alice's complete engine,
//! with the test listener, against a real server. In voice, the push-to-talk
//! key and the shortcuts are followed by the same listener; a held
//! shortcut toggles only once, like a click on the button.

use super::push_to_talk::watched;
use super::voice::join_salon;
use super::{Client, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::Intent;
use crate::audio::{Activation, FakeInput, InputBinding, InputEvent, MouseButton};
use crate::input::{ShortcutAction, ShortcutLine, Shortcuts};

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Back);
const MIC: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
const DEAFEN: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleDeafen);

/// A complete press (down then up) on a row.
fn tap(fake: &FakeInput, line: ShortcutLine) {
    fake.send_line(line, InputEvent::Pressed);
    fake.send_line(line, InputEvent::Released);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_shortcut_toggles_once_alongside_the_push_to_talk_key() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let fake = FakeInput::default();
    let mut prefs = AudioPrefs::default();
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(KEY);
    let mut alice = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
    alice.add_server(&server, "alice").await;
    // Outside voice, nothing is listened to.
    assert_eq!(fake.watching(), None);

    join_salon(&mut alice).await;
    watched(&fake, Some(KEY)).await;
    let list = fake.watching().expect("listener");
    let defaults = Shortcuts::default();
    assert_eq!((list.mic, list.deafen), (defaults.mic, defaults.deafen));

    // Microphone shortcut held: the system repeats the press, a single
    // toggle. The presses arrive in order: when the headset is
    // muted then restored, those of the microphone have all gone through.
    for _ in 0..4 {
        fake.send_line(MIC, InputEvent::Pressed);
    }
    fake.send_line(MIC, InputEvent::Released);
    tap(&fake, DEAFEN);
    alice
        .wait("headset muted", |view| view.controls.deafened)
        .await;
    tap(&fake, DEAFEN);
    let view = alice
        .wait("headset restored", |view| !view.controls.deafened)
        .await;
    assert!(view.controls.mic_muted, "a single microphone toggle");

    // Outside voice, nothing is listened to any more. (Voice in push-to-talk, with
    // these shortcuts also followed, is checked by `push_to_talk`.)
    alice.send(Intent::LeaveVoice);
    watched(&fake, None).await;
    assert_eq!(fake.watching(), None);
    alice.shutdown().await;
    server.shutdown().await;
}
