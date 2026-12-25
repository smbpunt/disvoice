//! Limits of the videos and right to send a webcam in the configuration
//! (F469, F470, F472 to F475): the file and the requests keep each other up
//! to date, both ways; `plan_config` and `apply_config`, the path of the
//! MCP server and of the bot, read and set the same keys.

mod common;
mod config_common;
mod files_common;
mod mirror_common;
mod raw_common;
mod support;
mod video_settings_common;

use common::Client;
use config_common::{Target, revision};
use disvoice_protocol::{
    ConfigText, DeletionPolicy, ErrorCode, ServerMessage, SharePolicy, ShareStopReason, VideoLimits,
};
use files_common::Session;
use mirror_common::{Paths, SETTLE, channel_block, log_until, mirror_file, start_mirrored};
use support::rejection;
use video_settings_common::{
    KEYS, announced, changed, heard, lines, next_limits, set, set_webcam, sit, start_webcam,
    webcam_lost, webcam_right, welcomed,
};

/// Each limit out of its bounds, or a word it does not accept.
const REFUSED: [(&str, &str); 6] = [
    ("\"480p\"", "\"720p\", \"1080p\" ou \"1440p\" attendu"),
    ("45", "30 ou 60 attendu"),
    ("99999", "de 1000 à 20000 kbit/s"),
    ("17", "de 1 à 16"),
    ("\"1440p\"", "\"480p\", \"720p\" ou \"1080p\" attendu"),
    ("499", "de 500 à 6000 kbit/s"),
];

/// The mirror file of `admin` with a voice channel, "salon", and these
/// lines, each under a comment of its own.
fn file_with(admin: &Client, lines: &[String]) -> String {
    let commented: String = (0..)
        .zip(lines)
        .map(|(index, line)| format!("# Ma note {index}.\n{line}\n"))
        .collect();
    mirror_file(admin, &channel_block(None, "salon", "voice"))
        .replace("# Les admins.\n", &format!("{commented}# Les admins.\n"))
}

/// F475: each limit set by a request is written to the file, the comments
/// kept; the same line edited in the file is applied and told to everyone.
#[tokio::test]
async fn each_limit_goes_both_ways() {
    let admin = Client::new();
    let paths = Paths::new();
    let defaults = lines(VideoLimits::default());
    paths.write(&file_with(&admin, &defaults));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;

    for count in 1..=KEYS.len() {
        let (before, wanted) = (changed(count - 1), changed(count));
        set(&mut root, wanted).await.unwrap();
        assert_eq!(next_limits(&mut bob).await, wanted);
        let line = &lines(wanted)[count - 1];
        let written = paths.file_until(|text| text.contains(line)).await;
        for index in 0..KEYS.len() {
            assert!(
                written.contains(&format!("# Ma note {index}.")),
                "{written}"
            );
        }

        paths.write(&written.replace(line, &defaults[count - 1]));
        assert_eq!(next_limits(&mut bob).await, before, "{line}");
        paths.write(&written);
        assert_eq!(next_limits(&mut bob).await, wanted, "{line}");
    }
    let state = welcomed(address, "dave").await;
    assert_eq!(state.video_limits, changed(6));
    server.shutdown().await;
}

/// F469, F475: the right of a channel goes both ways, and the file that
/// removes it turns the webcams off.
#[tokio::test]
async fn the_right_of_a_channel_goes_both_ways() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, &[]));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let lobby = bob.channel("salon");

    // Absent from the file until an admin sets it.
    set_webcam(&mut root, lobby, SharePolicy::Admins)
        .await
        .unwrap();
    let admins = "webcam = \"admins\"";
    let written = paths.file_until(|text| text.contains(admins)).await;
    assert!(written.contains("# Le canal salon."), "{written}");

    let right = |text: &str| written.replace(admins, &format!("webcam = \"{text}\""));
    let told = |right: SharePolicy| {
        move |message: &ServerMessage| match message {
            ServerMessage::LayoutChanged { channels, .. } => channels.iter().any(|channel| {
                matches!(channel.kind, disvoice_protocol::ChannelKind::Voice { webcam, .. }
                    if webcam == right)
            }),
            _ => false,
        }
    };
    paths.write(&right("everyone"));
    bob.wait_for(told(SharePolicy::Everyone)).await;
    sit(&mut bob, lobby).await;
    start_webcam(&mut bob).await.unwrap();
    paths.write(&right("nobody"));
    assert_eq!(webcam_lost(&mut bob).await, ShareStopReason::NotAllowed);
    assert_eq!(start_webcam(&mut bob).await, Err(ErrorCode::Forbidden));
    let state = welcomed(address, "dave").await;
    assert_eq!(webcam_right(&state, "salon"), SharePolicy::Nobody);
    server.shutdown().await;
}

/// F470, F472, F473: a value out of bounds is refused with its line and its
/// reason, the file left as it is and the limits unchanged.
#[tokio::test]
async fn a_value_out_of_bounds_is_refused_with_its_line() {
    let admin = Client::new();
    let paths = Paths::new();
    let valid = file_with(&admin, &lines(VideoLimits::default()));
    paths.write(&valid);
    let server = start_mirrored(&paths).await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let file = paths.file.display().to_string();
    let right = (
        "webcam",
        "\"parfois\"",
        "\"everyone\", \"admins\" ou \"nobody\"",
    );
    let limits = KEYS.iter().zip(REFUSED);
    let limits = limits.map(|(key, (value, reason))| (*key, value, reason));
    for (key, value, reason) in limits.chain([right]) {
        let line = format!("{key} = {value}");
        let start = format!("{key} = ");
        let invalid = match valid.lines().find(|line| line.starts_with(&start)) {
            Some(current) => valid.replace(current, &line),
            None => format!("{valid}{line}\n"),
        };
        let number = 1 + invalid.lines().position(|found| found == line).unwrap();
        paths.write(&invalid);
        let quoted = format!("« {key} »");
        let logged = log_until(|line| {
            line.contains(&file) && line.contains("invalid") && line.contains(&quoted)
        })
        .await;
        assert!(logged.contains(&format!("ligne {number}")), "{logged}");
        assert!(logged.contains(reason), "{logged}");
        tokio::time::sleep(SETTLE).await;
        assert_eq!(paths.read(), invalid);
    }
    let state = welcomed(server.local_addr(), "dave").await;
    assert_eq!(state.video_limits, VideoLimits::default());
    assert_eq!(webcam_right(&state, "salon"), SharePolicy::Everyone);
    let told = heard(&mut bob).await;
    assert!(told.iter().all(|m| announced(m).is_none()), "{told:?}");
    server.shutdown().await;
}

/// F474, F475: the file and a request change the limits at the same moment,
/// again and again: the last limits announced, those of a newcomer and those
/// of the file are the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_file_and_a_request_at_once_end_alike() {
    let admin = Client::new();
    let paths = Paths::new();
    let defaults = lines(VideoLimits::default());
    paths.write(&file_with(&admin, &defaults));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut last = VideoLimits::default();
    for round in 0..8 {
        let count = 1 + round % 5;
        // The file moves the number of webcams, the request the rest.
        let edited = format!("webcams_per_channel = {}", 5 + round);
        let current = lines(last)[3].clone();
        let text = paths.read().replace(&current, &edited);
        paths.write(&text);
        // About a poll later, before or after the file is read.
        tokio::time::sleep(mirror_common::POLL * u32::try_from(round % 3).unwrap()).await;
        set(&mut root, changed(count)).await.unwrap();
        tokio::time::sleep(SETTLE).await;
        let state = welcomed(address, &format!("passant{round}")).await;
        let told = heard(&mut bob).await;
        last = told
            .iter()
            .filter_map(announced)
            .next_back()
            .unwrap_or(last);
        assert_eq!(state.video_limits, last);
        let same = |text: &str| lines(last).iter().all(|line| text.contains(line));
        paths.file_until(same).await;
    }
    server.shutdown().await;
}

/// F475: the configuration read by the MCP server and the bot names every
/// key; the plan says each change in plain language, and applying it tells
/// everyone; a value out of bounds is refused with its line.
#[tokio::test]
async fn plan_and_apply_know_every_key() {
    let mut setup = config_common::setup().await;
    let (_client, mut member) = setup.member("membre").await;
    let channel = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n";
    config_common::apply(&mut setup.chief, &Target::new(&setup.admin, channel)).await;
    let read = setup.chief.get_config().await.unwrap();
    let mut wanted = read.toml.as_str().to_owned();
    let defaults = lines(VideoLimits::default());
    for (from, to) in defaults.iter().zip(&lines(changed(6))) {
        assert!(wanted.contains(from), "{from} missing:\n{wanted}");
        wanted = wanted.replace(from, to);
    }
    assert!(wanted.contains("webcam = \"everyone\""), "{wanted}");
    wanted = wanted.replace("webcam = \"everyone\"", "webcam = \"nobody\"");

    let text = ConfigText::new(wanted).unwrap();
    let plan = setup.chief.plan_config(text.clone(), read.revision).await;
    let plan = plan.unwrap();
    let said: Vec<&str> = plan.changes.iter().map(|c| c.summary.as_str()).collect();
    let said = said.join("\n");
    for expected in [
        "la définition maximale d'un partage d'écran de 1440p à 720p",
        "le rythme maximal d'un partage d'écran de 60 à 30 images par seconde",
        "le débit maximal d'un partage d'écran de 8000 à 6000 kbit/s",
        "le nombre maximal de webcams par canal de 8 à 4",
        "la définition maximale d'une webcam de 1080p à 480p",
        "le débit maximal d'une webcam de 3000 à 900 kbit/s",
        "webcam interdite",
    ] {
        assert!(said.contains(expected), "{expected} missing:\n{said}");
    }
    let refuse = DeletionPolicy::Refuse;
    let applied = setup.chief.apply_config(text, read.revision, refuse).await;
    applied.unwrap();
    let told = support::wait_for(&mut member, |m| announced(m).is_some()).await;
    assert_eq!(announced(&told), Some(changed(6)));

    let current = setup.chief.get_config().await.unwrap().toml;
    for ((key, line), (value, reason)) in KEYS.iter().zip(&lines(changed(6))).zip(REFUSED) {
        let invalid = format!("{key} = {value}");
        let text = current.as_str().replace(line, &invalid);
        let number = 1 + text.lines().position(|found| found == invalid).unwrap();
        let base = revision(&mut setup.chief).await;
        let text = ConfigText::new(text).unwrap();
        let refused = setup.chief.plan_config(text, base).await.map(|_| ());
        let ErrorCode::InvalidConfig { line, message } = rejection(refused) else {
            panic!("{invalid} accepted");
        };
        assert_eq!(line, Some(u32::try_from(number).unwrap()), "{message}");
        assert!(message.contains(reason), "{message}");
    }
    setup.server.shutdown().await;
}
