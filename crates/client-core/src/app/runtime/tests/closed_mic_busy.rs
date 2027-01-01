//! A cut does not wait for the engine (F447): while its loop is held by a
//! microphone that takes long to open, or by settings that take long to
//! write, muting the microphone, the shortcut and an admin stop the voice
//! at once. The frames are counted at Alice's, where they leave her machine.

use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use disvoice_protocol::{ServerMute, UserId};

use super::admin::{export_identity, import_identity, member_id, redeem};
use super::voice::{Sound, join_salon};
use super::{Client, WAIT, card_voice, channel, open_card, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Intent, Moderation};
use crate::app::view::AppView;
use crate::audio::fake_device::FakeStream;
use crate::audio::{DeviceChoice, FakeInput, InputEvent};
use crate::input::{ShortcutAction, ShortcutLine};
use crate::state::MicLock;

const MIC: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleMic);

/// Longest time between a cut and the last frame: way through the server
/// included, for an admin.
const REACTION: Duration = Duration::from_millis(400);

/// Alice speaks loudly for `span`.
async fn speak(sound: &mut Sound, span: Duration) {
    let end = Instant::now() + span;
    while Instant::now() < end {
        sound.tick(Some(0.3), &mut Vec::new());
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Witness: Alice's voice leaves her machine.
async fn goes_out(alice: &Client, sound: &mut Sound) {
    let before = alice.app.sent().voice_frames();
    let deadline = Instant::now() + WAIT;
    while alice.app.sent().voice_frames() < before + 25 {
        assert!(Instant::now() < deadline, "no frame, microphone open");
        speak(sound, Duration::from_millis(50)).await;
    }
}

/// Alice has just been cut, engine held: her voice stops, although the
/// engine has not seen the cut yet (`cut`).
async fn stops_while_held(alice: &Client, sound: &mut Sound, cut: fn(&AppView) -> bool) {
    speak(sound, REACTION).await;
    let before = alice.app.sent().voice_frames();
    speak(sound, Duration::from_secs(1)).await;
    let sent = alice.app.sent().voice_frames() - before;
    assert!(!cut(&alice.views.borrow()), "the engine was not held");
    assert_eq!(sent, 0, "frames sent after the cut");
}

/// Once the engine is free: the cut holds, and nothing went out meanwhile.
async fn stays_cut(alice: &mut Client, sound: &mut Sound, cut: fn(&AppView) -> bool) {
    let before = alice.app.sent().voice_frames();
    alice.wait("cut seen by the engine", cut).await;
    speak(sound, Duration::from_millis(500)).await;
    assert_eq!(alice.app.sent().voice_frames(), before);
}

/// Openings of a microphone held until dropped.
pub(super) struct HeldInputs {
    release: Option<std_mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl HeldInputs {
    fn hold(inputs: &Arc<Mutex<()>>) -> Self {
        let inputs = Arc::clone(inputs);
        let (release, released) = std_mpsc::channel::<()>();
        let (ready, held) = std_mpsc::channel();
        let thread = std::thread::spawn(move || {
            let _guard = inputs.lock().expect("openings");
            ready.send(()).expect("test waiting");
            let _ = released.recv();
        });
        held.recv().expect("openings held");
        Self {
            release: Some(release),
            thread: Some(thread),
        }
    }
}

impl Drop for HeldInputs {
    fn drop(&mut self) {
        self.release.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Alice chooses another microphone, which does not open: the engine is
/// held.
pub(super) async fn hold_the_opening(
    alice: &Client,
    choice: DeviceChoice,
    sound: &mut Sound,
) -> HeldInputs {
    let held = HeldInputs::hold(&alice.inputs_held);
    alice.send(Intent::SelectInput(choice));
    speak(sound, Duration::from_millis(200)).await;
    held
}

/// The awaited microphone opens at last.
pub(super) async fn open_at_last(held: HeldInputs, alice: &Client, sound: &mut Sound) {
    drop(held);
    let FakeStream::Input { sink, .. } = alice.stream().await else {
        panic!("microphone expected");
    };
    sound.mic = sink;
}

fn muted(view: &AppView) -> bool {
    view.controls.mic_muted
}

fn server_muted(view: &AppView) -> bool {
    view.controls.mic_lock == Some(MicLock::Admin)
}

/// Click, then shortcut.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_during_a_blocked_microphone_opening_stops_the_voice() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let fake = FakeInput::default();
    let input = Some(Box::new(fake.clone()) as Box<_>);
    let mut alice = Client::launch_with(AudioPrefs::default(), input).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    let mut sound = Sound::open(&alice).await;
    goes_out(&alice, &mut sound).await;

    let named = DeviceChoice::Device("fake:test".into());
    let held = hold_the_opening(&alice, named, &mut sound).await;
    goes_out(&alice, &mut sound).await;
    alice.send(Intent::ToggleMic);
    stops_while_held(&alice, &mut sound, muted).await;
    open_at_last(held, &alice, &mut sound).await;
    stays_cut(&mut alice, &mut sound, muted).await;
    alice.send(Intent::ToggleMic);
    goes_out(&alice, &mut sound).await;

    let default = DeviceChoice::SystemDefault;
    let held = hold_the_opening(&alice, default, &mut sound).await;
    fake.send_line(MIC, InputEvent::Pressed);
    fake.send_line(MIC, InputEvent::Released);
    stops_while_held(&alice, &mut sound, muted).await;
    open_at_last(held, &alice, &mut sound).await;
    stays_cut(&mut alice, &mut sound, muted).await;
    alice.send(Intent::ToggleMic);
    goes_out(&alice, &mut sound).await;

    alice.shutdown().await;
    server.shutdown().await;
}

/// Bob mutes or restores Alice, whose engine may be held.
async fn server_mute(bob: &mut Client, alice: UserId, mute: ServerMute) {
    bob.send(open_card(bob, alice));
    bob.wait("Alice's card", card_voice).await;
    bob.send(Intent::Moderate(Moderation::ServerMute(alice, mute)));
    bob.send(Intent::Cancel);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admin_mute_during_a_blocked_microphone_opening_stops_the_voice() {
    admin_mute_while_held(Identity::Original).await;
}

/// The import of an identity redoes all the connections: the cuts they
/// announce still reach the microphone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admin_mute_still_stops_the_voice_after_an_identity_import() {
    admin_mute_while_held(Identity::Imported).await;
}

/// Where Alice's identity comes from.
#[derive(PartialEq, Eq)]
enum Identity {
    Original,
    /// Her own, exported then imported.
    Imported,
}

async fn admin_mute_while_held(identity: Identity) {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let (mut alice, mut bob) = (Client::launch().await, Client::launch().await);
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut bob, &token.to_hex()).await;
    let alice_id = member_id(&mut bob, "alice").await;
    bob.send(Intent::Cancel);
    if identity == Identity::Imported {
        let file = data.path().join("alice.identity");
        export_identity(&mut alice, &file).await;
        import_identity(&mut alice, &file).await;
        alice.send(Intent::Cancel);
        let listed = |view: &AppView| !view.servers.is_empty();
        let view = alice.wait("server listed", listed).await;
        alice.send(Intent::SelectServer(view.servers[0].id));
        let back = |view: &AppView| channel(view, "salon").is_some();
        alice.wait("server displayed", back).await;
        // Streams of the settings, opened for the microphone level.
        while alice.streams.try_recv().is_ok() {}
    }
    join_salon(&mut alice).await;
    let mut sound = Sound::open(&alice).await;
    goes_out(&alice, &mut sound).await;

    let named = DeviceChoice::Device("fake:test".into());
    let held = hold_the_opening(&alice, named, &mut sound).await;
    goes_out(&alice, &mut sound).await;
    server_mute(&mut bob, alice_id, ServerMute::Muted).await;
    stops_while_held(&alice, &mut sound, server_muted).await;
    open_at_last(held, &alice, &mut sound).await;
    stays_cut(&mut alice, &mut sound, server_muted).await;
    server_mute(&mut bob, alice_id, ServerMute::Unmuted).await;
    goes_out(&alice, &mut sound).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Pipe in place of the temporary file the settings are first written to:
/// the writing is held, and the engine with it, until this is dropped.
#[cfg(unix)]
struct HeldWriting(std::path::PathBuf);

#[cfg(unix)]
impl HeldWriting {
    fn hold(settings: &std::path::Path) -> Self {
        let pipe = settings.with_extension("tmp");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("mkfifo").success());
        Self(pipe)
    }
}

#[cfg(unix)]
impl Drop for HeldWriting {
    /// Reads the pipe in a thread of its own, never waited for: nobody may
    /// be writing.
    fn drop(&mut self) {
        let pipe = std::mem::take(&mut self.0);
        std::thread::spawn(move || {
            let _ = std::fs::read(&pipe);
            // Left in place if the system refuses to flush a pipe to disk.
            let _ = std::fs::remove_file(&pipe);
        });
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_while_the_settings_are_being_written_stops_the_voice() {
    use crate::app::interface_prefs::INTERFACE_FILE;
    use crate::i18n::LanguageChoice;

    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    let mut sound = Sound::open(&alice).await;
    goes_out(&alice, &mut sound).await;

    let held = HeldWriting::hold(&alice.dir.path().join(INTERFACE_FILE));
    alice.send(Intent::SetLanguage(LanguageChoice::En));
    speak(&mut sound, Duration::from_millis(200)).await;
    goes_out(&alice, &mut sound).await;
    alice.send(Intent::ToggleMic);
    stops_while_held(&alice, &mut sound, muted).await;
    drop(held);
    stays_cut(&mut alice, &mut sound, muted).await;
    alice.send(Intent::ToggleMic);
    goes_out(&alice, &mut sound).await;

    alice.shutdown().await;
    server.shutdown().await;
}

/// Muted while the chain is starting: it sends nothing from its first sound
/// on, although the engine, held by a writing as soon as the chain has
/// started, has not seen the cut yet.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_while_the_chain_is_starting_holds_from_the_first_sound() {
    use crate::app::interface_prefs::INTERFACE_FILE;
    use crate::i18n::LanguageChoice;

    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let listed = |view: &AppView| channel(view, "salon").is_some();
    let view = alice.wait("salon", listed).await;
    let salon = channel(&view, "salon").expect("salon").id;

    let starting = HeldInputs::hold(&alice.inputs_held);
    let writing = HeldWriting::hold(&alice.dir.path().join(INTERFACE_FILE));
    alice.send(Intent::JoinVoice(salon));
    tokio::time::sleep(Duration::from_millis(500)).await;
    alice.send(Intent::SetLanguage(LanguageChoice::En));
    alice.send(Intent::ToggleMic);
    drop(starting);
    let mut sound = Sound::open(&alice).await;
    speak(&mut sound, Duration::from_secs(2)).await;
    assert!(!muted(&alice.views.borrow()), "the engine was not held");
    assert_eq!(alice.app.sent().voice_frames(), 0, "frames sent");
    drop(writing);
    stays_cut(&mut alice, &mut sound, muted).await;
    alice.send(Intent::ToggleMic);
    goes_out(&alice, &mut sound).await;

    alice.shutdown().await;
    server.shutdown().await;
}
