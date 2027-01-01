//! `disvoice-cli playback` against a real server whose YouTube is a fake one
//! (F515, F522 to F525): the real one is never contacted.

mod support;

/// The fake network of the tests of the server.
#[path = "../../server/tests/common"]
#[allow(dead_code)]
mod common {
    pub mod fake_net;
    pub mod fake_site;
    pub mod fake_tls;
}
#[path = "../../server/tests/youtube_common/mod.rs"]
mod youtube_common;

use std::path::Path;
use std::process::{Command, Output};

use disvoice_client_core::{Connection, Identity, ServerState};
use disvoice_protocol::{
    ChannelId, ClientMessage, PlaybackEvent, PlaybackReport, PlaybackRequest, SelfVoice,
    ServerMessage,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use support::{CLI, arguments, member, wait_for};
use tempfile::TempDir;
use youtube_common::{Youtube, oembed_path};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

/// A server with this admin, and a voice channel that shares its name with a
/// text channel listed before it, whose YouTube is fake.
async fn server(data: &TempDir, youtube: &Youtube, admin: &Path) -> RunningServer {
    let identity = Identity::load_or_create(admin).unwrap().0;
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\nadmins = [\"{}\"]\n\
         [[channels]]\nname = \"salon\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        identity.public_key()
    ))
    .unwrap();
    let options = ServerOptions {
        outbound: youtube.outbound(),
        ..ServerOptions::new(config, data.path().to_path_buf())
    };
    start(options).await.unwrap()
}

/// A member who stays in the voice channel, so that what plays there goes on
/// between two runs of the command line.
async fn listener(server: &RunningServer) -> (Connection, ChannelId) {
    let mut listener = member(server, "lou").await;
    let channels = ServerState::from_welcome(listener.welcome());
    let salon = channels.channels()[1].id;
    let join = ClientMessage::JoinVoice {
        channel_id: salon,
        self_voice: SelfVoice::Open,
    };
    let id = listener.send(join).await.unwrap();
    wait_for(&mut listener, |message| match message {
        ServerMessage::Ack { request_id } if *request_id == id => Some(()),
        _ => None,
    })
    .await;
    (listener, salon)
}

/// How many people entered a voice channel since the last look.
async fn arrivals(listener: &mut Connection, salon: ChannelId) -> usize {
    let request = PlaybackRequest::FetchPlayback { channel_id: salon };
    let id = listener.send(ClientMessage::Playback(request)).await;
    let (id, mut entered) = (id.unwrap(), 0);
    wait_for(listener, |message| match message {
        ServerMessage::VoiceJoined { .. } => {
            entered += 1;
            None
        }
        ServerMessage::Ack { request_id } if *request_id == id => Some(()),
        _ => None,
    })
    .await;
    entered
}

/// Runs `playback <command> --channel salon <rest>` under `nickname`.
async fn try_as(nickname: &str, dir: &Path, server: &RunningServer, command: &[&str]) -> Output {
    let mut args = vec![command[0], "--channel", "salon"];
    args.extend(&command[1..]);
    let mut args = arguments(dir, server, "playback", &args);
    // `arguments` names every run "clio"; a nickname belongs to one identity.
    let name = args.iter().position(|arg| arg == "clio").unwrap();
    args[name] = nickname.to_owned();
    tokio::task::spawn_blocking(move || Command::new(CLI).args(args).output())
        .await
        .unwrap()
        .unwrap()
}

/// Same, and it must succeed; its standard output.
async fn playback_as(
    nickname: &str,
    dir: &Path,
    server: &RunningServer,
    command: &[&str],
) -> String {
    let output = try_as(nickname, dir, server, command).await;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    stdout
}

async fn playback(dir: &Path, server: &RunningServer, command: &[&str]) -> String {
    playback_as("clio", dir, server, command).await
}

/// F515, F522, F523: a member launches videos by their link and drives
/// what plays with each subcommand.
#[tokio::test(flavor = "multi_thread")]
async fn a_video_is_launched_and_driven_from_the_command_line() {
    let youtube = Youtube::new();
    let (data, admin, clio) = (tempdir(), tempdir(), tempdir());
    let server = server(&data, &youtube, admin.path()).await;
    let _listener = listener(&server).await;
    let (dir, mut videos) = (clio.path(), Vec::new());

    for (title, told) in [
        ("Un", "Vidéo lancée."),
        ("Deux", "place 1"),
        ("Trois", "place 2"),
    ] {
        let video = youtube.video(title);
        let link = format!("https://youtu.be/{}", video.as_str());
        let output = playback(dir, &server, &["play", &link]).await;
        assert!(output.contains(told), "{output}");
        videos.push(oembed_path(&video));
    }
    assert_eq!(youtube.paths(), videos);

    let output = playback(dir, &server, &["queue"]).await;
    assert!(output.contains("« Un » (clio) : en attente"), "{output}");
    assert!(output.contains("1. « Deux » (clio)"), "{output}");
    assert!(output.contains("2. « Trois » (clio)"), "{output}");
    assert!(!output.contains("Musique"), "{output}");
    // No music: nothing is asked, nothing changes.
    let refused = try_as("clio", dir, &server, &["skip", "--media", "music"]).await;
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("nothing plays"), "{stderr}");
    assert!(!refused.status.success());

    playback(dir, &server, &["pause"]).await;
    playback(dir, &server, &["seek", "83"]).await;
    playback(dir, &server, &["speed", "1,5"]).await;
    let output = playback(dir, &server, &["queue"]).await;
    assert!(
        output.contains("en pause à 1:23 / ?, vitesse 1.5"),
        "{output}"
    );
    assert!(!output.contains("Volume"), "{output}");

    playback(dir, &server, &["resume"]).await;
    let output = playback(dir, &server, &["queue"]).await;
    assert!(output.contains("« Un » (clio) : en attente"), "{output}");

    playback(dir, &server, &["remove", "2"]).await;
    let output = playback(dir, &server, &["queue"]).await;
    assert!(!output.contains("Trois"), "{output}");

    playback(dir, &server, &["skip", "--media", "vidéo"]).await;
    let output = playback(dir, &server, &["queue"]).await;
    assert!(output.contains("« Deux » (clio)"), "{output}");
    assert!(!output.contains("« Un »"), "{output}");
}

/// F524: a member only clears their own entries; an admin clears everything
/// and stops, without entering the channel.
#[tokio::test(flavor = "multi_thread")]
async fn clear_and_stop_follow_the_role() {
    let youtube = Youtube::new();
    let (data, admin, clio) = (tempdir(), tempdir(), tempdir());
    let server = server(&data, &youtube, admin.path()).await;
    let (mut listener, salon) = listener(&server).await;
    for title in ["Un", "Deux"] {
        let link = format!("https://youtu.be/{}", youtube.video(title).as_str());
        playback(clio.path(), &server, &["play", &link]).await;
    }

    let refused = try_as("clio", clio.path(), &server, &["stop"]).await;
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && stderr.contains("Forbidden"),
        "{stderr}"
    );

    let root = admin.path();
    let link = format!("https://youtu.be/{}", youtube.video("Trois").as_str());
    playback_as("root", root, &server, &["play", &link]).await;
    playback(clio.path(), &server, &["clear"]).await;
    let output = playback_as("root", root, &server, &["queue"]).await;
    assert!(
        output.contains("« Un »") && !output.contains("Deux") && output.contains("Trois"),
        "{output}"
    );
    assert!(arrivals(&mut listener, salon).await > 0);
    playback_as("root", root, &server, &["clear"]).await;
    let output = playback_as("root", root, &server, &["queue"]).await;
    assert!(
        output.contains("« Un »") && !output.contains("Trois"),
        "{output}"
    );

    playback_as("root", root, &server, &["stop"]).await;
    let output = playback_as("root", root, &server, &["queue"]).await;
    assert!(output.contains("Rien ne joue."), "{output}");
    assert_eq!(arrivals(&mut listener, salon).await, 0);
}

/// F539: `--text` says where the note goes; by name, a text channel comes
/// before the voice channel of the same name.
#[tokio::test(flavor = "multi_thread")]
async fn the_note_goes_to_the_text_channel_asked_for() {
    let youtube = Youtube::new();
    let (data, admin, clio) = (tempdir(), tempdir(), tempdir());
    let server = server(&data, &youtube, admin.path()).await;
    let (mut listener, salon) = listener(&server).await;
    let link = format!("https://youtu.be/{}", youtube.video("Un").as_str());
    playback(clio.path(), &server, &["play", &link, "--text", "salon"]).await;

    let entry_id = wait_for(&mut listener, |message| match message {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged { current, .. }) => {
            current.as_ref().map(|current| current.entry.entry_id)
        }
        _ => None,
    })
    .await;
    let report = PlaybackReport::Blocked;
    for request in [
        PlaybackRequest::WatchPlayback { entry_id },
        PlaybackRequest::ReportPlayback { entry_id, report },
    ] {
        let request = ClientMessage::Playback(request);
        listener.send(request).await.unwrap();
    }
    let noted = wait_for(&mut listener, |message| match message {
        ServerMessage::MessageCreated { message } => Some(message.channel_id),
        _ => None,
    })
    .await;
    let channels = ServerState::from_welcome(listener.welcome());
    assert_eq!(noted, channels.channels()[0].id);
    assert_ne!(noted, salon);
}

/// What the command line refuses by itself, or finds nothing to act on.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_to_act_on_is_an_error() {
    let youtube = Youtube::new();
    let (data, admin) = (tempdir(), tempdir());
    let server = server(&data, &youtube, admin.path()).await;
    for (command, told) in [
        (&["skip"][..], "nothing plays"),
        (&["stop"], "nothing plays"),
        (&["clear", "--media", "music"], "nothing plays"),
        (&["speed", "2"], "no video plays"),
        (&["remove", "1"], "no entry 1"),
        (&["play", "a title"], "not the link"),
        (&["volume", "30"], "unexpected argument 'volume'"),
    ] {
        let output = try_as("root", admin.path(), &server, command).await;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{command:?}");
        assert!(stderr.contains(told), "{stderr}");
    }
    assert!(youtube.paths().is_empty());
}

fn tempdir() -> TempDir {
    tempfile::tempdir().unwrap()
}
