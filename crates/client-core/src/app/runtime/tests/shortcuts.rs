//! Raccourcis globaux de bout en bout (F145) : moteur complet d'Alice,
//! avec l'écoute de test, contre un vrai serveur. Dans le vocal, la touche
//! de push-to-talk et les raccourcis sont suivis par la même écoute ; un
//! raccourci tenu ne bascule qu'une fois, comme un clic sur le bouton.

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

/// Un appui complet (enfoncé puis relâché) sur une ligne.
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
    // Hors du vocal, rien n'est écouté.
    assert_eq!(fake.watching(), None);

    join_salon(&mut alice).await;
    watched(&fake, Some(KEY)).await;
    let list = fake.watching().expect("écoute");
    let defaults = Shortcuts::default();
    assert_eq!((list.mic, list.deafen), (defaults.mic, defaults.deafen));

    // Raccourci du micro tenu : le système répète l'appui, une seule
    // bascule. Les appuis arrivent dans l'ordre : quand le casque est
    // coupé puis rétabli, ceux du micro sont tous passés.
    for _ in 0..4 {
        fake.send_line(MIC, InputEvent::Pressed);
    }
    fake.send_line(MIC, InputEvent::Released);
    tap(&fake, DEAFEN);
    alice
        .wait("casque coupé", |view| view.controls.deafened)
        .await;
    tap(&fake, DEAFEN);
    let view = alice
        .wait("casque rétabli", |view| !view.controls.deafened)
        .await;
    assert!(view.controls.mic_muted, "une seule bascule du micro");

    // Hors du vocal, plus rien n'est écouté. (La voix en push-to-talk, avec
    // ces raccourcis suivis aussi, est vérifiée par `push_to_talk`.)
    alice.send(Intent::LeaveVoice);
    watched(&fake, None).await;
    assert_eq!(fake.watching(), None);
    alice.shutdown().await;
    server.shutdown().await;
}
