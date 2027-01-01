//! The music of the channels end to end (F526, F544): a real server, a fake
//! music program, and what comes out of the speakers of complete clients.

mod program;

use std::path::Path;
use std::time::{Duration, Instant};

use disvoice_server::{Config, RunningServer, ServerOptions, start};

use super::voice::{Sound, connected, speaking};
use super::{Client, WAIT, channel};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Field, Intent, Slider, TrackPoint};
use crate::audio::ListenVolume;
use crate::audio::MUSIC_FULL_LEVEL;
use crate::audio::test_signals::{amplitude_at, near};
use program::Program;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../../../server/tests/open_defaults.toml");

/// Amplitude of the pieces.
const LOUD: f32 = 0.4;

/// Their level once heard, at 100%.
const HEARD: f32 = LOUD * MUSIC_FULL_LEVEL;

/// Two pieces: their identifiers end with their tones, in hertz.
const LOW: (&str, f32) = ("morceau0400", 400.0);
const HIGH: (&str, f32) = ("morceau1000", 1_000.0);

/// Length measured, at the end of what was heard: 200 ms.
const TAIL: usize = 9_600;

/// Server with two voice channels, and its music program, connected.
async fn server(data: &Path) -> RunningServer {
    let config = format!(
        "name = \"Chez nous\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [playback]\ncompanion_key = \"{}\"\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         [[channels]]\nname = \"autre\"\ntype = \"voice\"\n",
        program::public_key().to_hex()
    );
    let config = Config::from_toml(&config).expect("valid configuration");
    let server = start(ServerOptions::new(config, data.to_path_buf())).await;
    let server = server.expect("server start");
    let program = Program::connect(server.local_addr().port()).await;
    tokio::spawn(program.serve());
    server
}

/// Someone in a voice channel, and what comes out of their speaker.
struct Listener {
    client: Client,
    sound: Sound,
    heard: Vec<f32>,
}

impl Listener {
    /// Arrives in "salon", the music at this volume.
    async fn arrive(server: &RunningServer, nickname: &str, percent: u16) -> Self {
        let mut prefs = AudioPrefs::default();
        prefs.music_volume = ListenVolume::from_percent(percent).expect("volume");
        let mut client = Client::launch_with(prefs, None).await;
        client.add_server(server, nickname).await;
        join(&mut client, "salon").await;
        let sound = Sound::open(&client).await;
        Self {
            client,
            sound,
            heard: Vec::new(),
        }
    }

    /// Moves to this channel.
    async fn goes_to(&mut self, name: &str) {
        join(&mut self.client, name).await;
        self.heard.clear();
    }

    /// Types this command in the text channel.
    fn says(&self, command: &str) {
        self.client
            .send(Intent::Edit(Field::Composer, command.into()));
        self.client.send(Intent::SendDraft);
    }

    fn launches(&self, (video, _): (&str, f32)) {
        self.says(&format!("!play https://youtu.be/{video}"));
    }
}

/// Joins this voice channel.
async fn join(client: &mut Client, name: &str) {
    let view = client
        .wait("the channel", |view| channel(view, name).is_some())
        .await;
    let id = channel(&view, name).expect("channel").id;
    client.send(Intent::JoinVoice(id));
    client
        .wait("in the channel", |view| {
            connected(view) && view.voice.as_ref().is_some_and(|bar| bar.channel == id)
        })
        .await;
}

/// The speakers and the microphones turn for `span`.
async fn run(listeners: &mut [&mut Listener], span: Duration) {
    let end = Instant::now() + span;
    while Instant::now() < end {
        for listener in &mut *listeners {
            listener.sound.tick(None, &mut listener.heard);
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Levels of both pieces in the last sounds heard.
fn levels(heard: &[f32]) -> [f32; 2] {
    let tail = &heard[heard.len().saturating_sub(TAIL)..];
    [LOW, HIGH].map(|(_, tone)| amplitude_at(tail, tone))
}

/// Everyone hears both pieces at these levels, within a while and still half a
/// second later.
async fn hear(listeners: &mut [&mut Listener], expected: &[[f32; 2]]) {
    let right = |listeners: &[&mut Listener]| {
        listeners.iter().zip(expected).all(|(listener, expected)| {
            let found = levels(&listener.heard);
            let close = |(found, expected): (&f32, &f32)| near(*found, *expected, HEARD, 0.1);
            listener.heard.len() >= TAIL && found.iter().zip(expected).all(close)
        })
    };
    let deadline = Instant::now() + WAIT;
    loop {
        run(listeners, Duration::from_millis(50)).await;
        if right(listeners) {
            run(listeners, Duration::from_millis(500)).await;
            if right(listeners) {
                return;
            }
        }
        let found: Vec<_> = listeners.iter().map(|one| levels(&one.heard)).collect();
        assert!(Instant::now() < deadline, "{found:?}, not {expected:?}");
    }
}

/// Alice and Bob are alone in "salon", and neither speaks.
fn nobody_speaks(client: &Client) {
    let view = client.views.borrow().clone();
    let salon = channel(&view, "salon").expect("salon");
    assert_eq!(salon.participants.len(), 2);
    for name in ["alice", "bob"] {
        assert_eq!(speaking(&view, name), Some(false), "{name}");
    }
}

/// The music launched in the channel is heard there, at the volume of each one;
/// a pause, the volume and the headset act on it; nobody seems to speak. In the
/// other channel, only the music of the other channel is heard, and back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_music_of_the_channel_is_heard() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Listener::arrive(&server, "alice", 100).await;
    let mut bob = Listener::arrive(&server, "bob", 50).await;
    alice.launches(LOW);
    hear(
        &mut [&mut alice, &mut bob],
        &[[HEARD, 0.0], [HEARD / 2.0, 0.0]],
    )
    .await;
    nobody_speaks(&alice.client);

    alice.says("!pause");
    hear(&mut [&mut alice, &mut bob], &[[0.0; 2]; 2]).await;
    alice.says("!resume");
    let volume = TrackPoint::new(250, 1_000).expect("place");
    bob.client
        .send(Intent::Slide(Slider::PlaybackVolume, volume));
    bob.client
        .send(Intent::ReleaseSlider(Slider::PlaybackVolume));
    alice.client.send(Intent::ToggleDeafen);
    hear(&mut [&mut alice, &mut bob], &[[0.0; 2], [HEARD / 4.0, 0.0]]).await;
    alice.client.send(Intent::ToggleDeafen);
    hear(
        &mut [&mut alice, &mut bob],
        &[[HEARD, 0.0], [HEARD / 4.0, 0.0]],
    )
    .await;

    alice.goes_to("autre").await;
    hear(&mut [&mut alice], &[[0.0; 2]]).await;
    alice.launches(HIGH);
    hear(
        &mut [&mut alice, &mut bob],
        &[[0.0, HEARD], [HEARD / 4.0, 0.0]],
    )
    .await;
    alice.goes_to("salon").await;
    hear(
        &mut [&mut alice, &mut bob],
        &[[HEARD, 0.0], [HEARD / 4.0, 0.0]],
    )
    .await;

    alice.client.shutdown().await;
    bob.client.shutdown().await;
    server.shutdown().await;
}
