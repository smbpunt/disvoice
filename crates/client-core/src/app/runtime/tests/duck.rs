//! Others lowered under a priority speaker, end to end (F433 to F438),
//! against a real server: Alice, admin, holds the key and says nothing;
//! Carol speaks; what Bob and Alice hear of her is measured.

use std::time::{Duration, Instant};

use disvoice_protocol::PriorityAttenuation;

use super::admin::redeem;
use super::voice::{Sound, join_salon};
use super::{Client, WAIT, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{AdminIntent, AdminServerIntent, AdminTab, Intent};
use crate::audio::test_signals::rms;
use crate::audio::{FakeInput, InputBinding, InputEvent, MouseButton};
use crate::input::ShortcutLine;

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Forward);

/// Length measured, at the end of what was heard: 200 ms.
const TAIL: usize = 9_600;

struct Room {
    alice: Sound,
    bob: Sound,
    carol: Sound,
    /// Voice only, without its silences: on a loaded machine, late frames
    /// leave some, which are not a voice that goes down.
    heard_by_alice: Vec<f32>,
    heard_by_bob: Vec<f32>,
}

/// Least voice listened to by Alice during each attenuation: 600 ms.
const LISTENED: usize = 3 * TAIL;

/// Level of the last sounds heard.
fn level(heard: &[f32]) -> f32 {
    rms(&heard[heard.len().saturating_sub(TAIL)..])
}

impl Room {
    /// Carol speaks for `ms`.
    async fn run(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.carol.tick(Some(0.3), &mut Vec::new());
            let mut heard = Vec::new();
            self.alice.tick(None, &mut heard);
            heard.retain(|sample| *sample != 0.0);
            self.heard_by_alice.extend(heard);
            self.bob.tick(None, &mut self.heard_by_bob);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// Carol speaks until Bob hears her at `expected`, and still does after
    /// half a second.
    async fn bob_hears(&mut self, expected: f32) {
        let close = |heard: &[f32]| (level(heard) / expected - 1.0).abs() < 0.1;
        let deadline = Instant::now() + WAIT;
        loop {
            self.run(50).await;
            if close(&self.heard_by_bob) {
                self.run(500).await;
                if close(&self.heard_by_bob) {
                    return;
                }
            }
            let heard = level(&self.heard_by_bob);
            assert!(Instant::now() < deadline, "{heard} heard, not {expected}");
        }
    }

    /// Carol speaks until Alice has heard enough of her since the last call,
    /// always at `expected`.
    async fn alice_has_heard(&mut self, expected: f32) {
        let deadline = Instant::now() + WAIT;
        while self.heard_by_alice.len() < LISTENED {
            assert!(Instant::now() < deadline, "voice expected at Alice's");
            self.run(50).await;
        }
        for heard in self.heard_by_alice.as_chunks::<TAIL>().0 {
            assert!(level(heard) > 0.8 * expected, "{} at Alice's", level(heard));
        }
        self.heard_by_alice.clear();
    }
}

/// F433, F434, F436, F438: Carol goes down to 30 % at Bob's while Alice holds
/// the key, to 40 % when the attenuation changes meanwhile, then comes back;
/// at Alice's, she never goes down.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_others_are_lowered_while_an_admin_holds_the_key() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let fake = FakeInput::default();
    let mut prefs = AudioPrefs::default();
    prefs.priority_speaker = Some(KEY);
    let mut alice = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
    let (mut bob, mut carol) = (Client::launch().await, Client::launch().await);
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carol.add_server(&server, "carol").await;
    redeem(&mut alice, &token.to_hex()).await;
    for client in [&mut alice, &mut bob, &mut carol] {
        join_salon(client).await;
    }
    let mut room = Room {
        alice: Sound::open(&alice).await,
        bob: Sound::open(&bob).await,
        carol: Sound::open(&carol).await,
        heard_by_alice: Vec::new(),
        heard_by_bob: Vec::new(),
    };
    // A sine of 0.3 heard in full.
    let full = 0.3 / 2_f32.sqrt();
    room.bob_hears(full).await;
    let watching = fake.watching().expect("keys followed");
    assert_eq!(watching.priority_speaker, Some(KEY));

    fake.send_line(ShortcutLine::PrioritySpeaker, InputEvent::Pressed);
    room.heard_by_alice.clear();
    room.bob_hears(0.3 * full).await;
    room.alice_has_heard(full).await;
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    alice.send(Intent::Admin(AdminIntent::Server(
        AdminServerIntent::SetAttenuation(PriorityAttenuation::from_percent(60).expect("percent")),
    )));
    room.bob_hears(0.4 * full).await;
    room.alice_has_heard(full).await;

    fake.send_line(ShortcutLine::PrioritySpeaker, InputEvent::Released);
    room.bob_hears(full).await;

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    server.shutdown().await;
}
