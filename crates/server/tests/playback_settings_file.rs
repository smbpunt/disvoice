//! Rights and settings of the music and videos in the configuration (F541,
//! F542, F545): the file and the requests keep each other up to date, both
//! ways, live, from the first start; `plan_config` and `apply_config`, the
//! path of the MCP server and of the bot, know the same keys.

mod common;
mod config_common;
mod files_common;
mod mirror_common;
mod playback_common;
mod raw_common;
mod support;

use common::Client;
use common::settings::Whom;
use config_common::{Target, revision};
use disvoice_protocol::{ChangeAction, CompanionState, ConfigText, DeletionPolicy, ErrorCode};
use files_common::Session;
use mirror_common::{
    POLL, Paths, SETTLE, channel_block, has_channel, log_until, mirror_file, start_mirrored,
    try_start,
};
use playback_common::{
    KEY, OFF, ON, OTHER_KEY, heard, next_right, next_status, next_switch, right, set_right, status,
    status_of, switch, switched, welcomed,
};
use support::rejection;

/// The switch, on, as `file_with` writes it: other sections have one too.
const SWITCH: &str = "[playback]\nenabled = true\n";

/// The mirror file of `admin` with a voice channel, "salon", and these lines
/// in `[playback]`.
fn file_with(admin: &Client, lines: &str) -> String {
    let channel = channel_block(None, "salon", "voice");
    let section = format!("# Ma lecture.\n[playback]\n{lines}");
    mirror_file(admin, &format!("{section}{channel}"))
}

/// F542: the switch set by a request is written to the file, the comments
/// kept; the same line edited in the file is applied and told to everyone.
#[tokio::test]
async fn the_switch_goes_both_ways() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, "# Mon choix.\nenabled = true\n"));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;

    switch(&mut root, OFF).await.unwrap();
    assert_eq!(next_switch(&mut bob).await, OFF);
    let off = "# Mon choix.\nenabled = false\n";
    let written = paths.file_until(|text| text.contains(off)).await;
    assert!(written.contains("# Ma lecture.\n[playback]"), "{written}");

    paths.write(&written.replace(off, "# Mon choix.\nenabled = true\n"));
    assert_eq!(next_switch(&mut bob).await, ON);
    assert_eq!(welcomed(address, "dave").await.features.playback, ON);
    server.shutdown().await;
}

/// F545, F546: the key of the music program comes from the file; the admins
/// learn it, the members hear nothing; the line removed, no program is
/// declared any more.
#[tokio::test]
async fn the_key_of_the_file_is_applied_live() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, "enabled = true\n"));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let none = (ON, CompanionState::NotConfigured);
    assert_eq!(status(&mut root).await, Ok(none.clone()));
    // Its identifiers written by the server.
    let without = paths.file_until(|text| has_channel(text, 1)).await;

    let line = format!("enabled = true\n# Sur le NAS.\ncompanion_key = \"{KEY}\"\n");
    let declared = without.replace(SWITCH, &format!("[playback]\n{line}"));
    paths.write(&declared);
    assert_eq!(next_status(&mut root).await, (ON, CompanionState::Absent));
    // The switch of a client leaves the key and its comment.
    switch(&mut root, OFF).await.unwrap();
    let kept = line.replace("true", "false");
    let off = paths.file_until(|text| text.contains(&kept)).await;
    paths.write(&off.replace(&kept, "enabled = true\n"));
    loop {
        if next_status(&mut root).await == none {
            break;
        }
    }
    let to_bob = heard(&mut bob, address, "un").await;
    let states: Vec<_> = to_bob.iter().filter_map(switched).collect();
    assert_eq!(states, [OFF, ON], "the switch alone is told to the members");
    assert!(!to_bob.iter().any(|m| status_of(m).is_some()), "{to_bob:?}");
    server.shutdown().await;
}

/// F546: an admin added by the very change that declares the key hears the
/// status, without asking for it.
#[tokio::test]
async fn an_admin_named_with_the_key_hears_the_status() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, "enabled = true\n"));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let promoted = Client::new();
    let mut bob = Session::open(address, &promoted, "bob").await;
    let written = paths.file_until(|text| has_channel(text, 1)).await;

    let root_key = format!("\"{}\"", admin.identity.public_key().to_hex());
    let bob_key = format!("\"{}\"", promoted.identity.public_key().to_hex());
    let line = format!("enabled = true\ncompanion_key = \"{KEY}\"\n");
    let changed = written
        .replace(&root_key, &format!("{root_key}, {bob_key}"))
        .replace(SWITCH, &format!("[playback]\n{line}"));
    paths.write(&changed);
    assert_eq!(next_status(&mut bob).await, (ON, CompanionState::Absent));
    server.shutdown().await;
}

/// F541: the right of a channel goes both ways.
#[tokio::test]
async fn the_right_of_a_channel_goes_both_ways() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&file_with(&admin, ""));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let lobby = root.channel("salon");

    // Absent from the file until an admin sets it.
    set_right(&mut root, lobby, Whom::Admins).await.unwrap();
    assert!(!next_right(&mut bob, "salon").await);
    let admins = "launch = []";
    let written = paths.file_until(|text| text.contains(admins)).await;
    assert!(written.contains("# Le canal salon."), "{written}");

    let everyone = format!("launch = {}", Whom::Everyone.in_file());
    paths.write(&written.replace(admins, &everyone));
    assert!(next_right(&mut bob, "salon").await);
    let state = welcomed(address, "dave").await;
    assert!(right(&state, "salon"));
    server.shutdown().await;
}

/// F541, F542, F545: what the file says holds from the first start, is not
/// written over by the values of a new database, and is still there after a
/// restart.
#[tokio::test]
async fn a_filled_file_holds_from_the_first_start() {
    let admin = Client::new();
    let paths = Paths::new();
    let lines = format!("enabled = false\ncompanion_key = \"{KEY}\"\n");
    let text = format!("{}launch = []\n", file_with(&admin, &lines));
    paths.write(&text);
    for start in ["first", "second"] {
        let server = start_mirrored(&paths).await;
        let mut root = Session::open(server.local_addr(), &admin, "root").await;
        assert_eq!(root.server.features.playback, OFF, "{start}");
        let state = welcomed(server.local_addr(), &format!("{start}-bob")).await;
        assert!(!right(&state, "salon"), "{start}");
        let expected = (OFF, CompanionState::Absent);
        assert_eq!(status(&mut root).await, Ok(expected), "{start}");
        tokio::time::sleep(SETTLE).await;
        for line in lines.lines().chain(["launch = []"]) {
            assert!(paths.read().contains(line), "{start}: {}", paths.read());
        }
        server.shutdown().await;
    }
}

/// F545: a malformed key is refused with its line and a clear reason: at the
/// first start, the server does not start; live, the file is left as it is
/// and the key does not change.
#[tokio::test]
async fn a_malformed_key_is_refused_with_its_line() {
    let admin = Client::new();
    let paths = Paths::new();
    let valid = file_with(&admin, &format!("companion_key = \"{KEY}\"\n"));
    let off_curve = format!("02{}", "0".repeat(62));
    let refused = [
        (valid.replace(KEY, &KEY[..63]), "64 caractères hexadécimaux"),
        (valid.replace(KEY, &off_curve), "clé publique Ed25519"),
    ];
    let line = |text: &str| {
        let found = |line: &str| line.starts_with("companion_key");
        text.lines().position(found).unwrap() + 1
    };
    paths.write(&refused[0].0);
    let Err(error) = try_start(&paths, None).await else {
        panic!("started on an invalid file");
    };
    let error = error.to_string();
    let place = format!("ligne {}", line(&refused[0].0));
    for expected in [&*place, "« companion_key »", refused[0].1] {
        assert!(error.contains(expected), "{expected}: {error}");
    }

    paths.write(&valid);
    let server = start_mirrored(&paths).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let file = paths.file.display().to_string();
    for (text, reason) in refused {
        paths.write(&text);
        let logged = log_until(|line| line.contains(&file) && line.contains(reason)).await;
        assert!(logged.contains(&place), "{logged}");
        tokio::time::sleep(SETTLE).await;
        assert_eq!(paths.read(), text);
    }
    assert_eq!(status(&mut root).await, Ok((ON, CompanionState::Absent)));
    server.shutdown().await;
}

/// F542, F545: the file changes the key while a client moves the switch,
/// again and again: neither undoes the other, and the file says both.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_file_and_a_request_at_once_keep_both_changes() {
    let admin = Client::new();
    let paths = Paths::new();
    let lines = format!("enabled = true\ncompanion_key = \"{KEY}\"\n");
    paths.write(&file_with(&admin, &lines));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    paths.file_until(|text| has_channel(text, 1)).await;
    let keys = [KEY, OTHER_KEY];
    for round in 0..8 {
        let (from, to) = (keys[round % 2], keys[(round + 1) % 2]);
        let state = [OFF, ON][round % 2];
        paths.write(&paths.read().replace(from, to));
        // About a poll later, before or after the file is read.
        tokio::time::sleep(POLL * u32::try_from(round % 3).unwrap()).await;
        switch(&mut root, state).await.unwrap();
        let expected = format!(
            "enabled = {}\ncompanion_key = \"{to}\"",
            ["false", "true"][round % 2]
        );
        paths.file_until(|text| text.contains(&expected)).await;
        tokio::time::sleep(SETTLE).await;
        assert!(paths.read().contains(&expected), "{}", paths.read());
        let to_bob = heard(&mut bob, address, &format!("passant{round}")).await;
        let last = to_bob.iter().filter_map(switched).next_back();
        assert_eq!(last, Some(state), "round {round}");
        let state = (state, CompanionState::Absent);
        assert_eq!(status(&mut root).await, Ok(state));
    }
    server.shutdown().await;
}

/// F542: the configuration read by the MCP server and the bot names every
/// key; the plan says each change in plain language, without deletion, and
/// applying it tells everyone; a malformed key is refused with its line.
#[tokio::test]
async fn plan_and_apply_know_every_key() {
    let mut setup = config_common::setup().await;
    let address = setup.server.local_addr();
    let channel = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n";
    config_common::apply(&mut setup.chief, &Target::new(&setup.admin, channel)).await;
    let mut member = Session::open(address, &Client::new(), "membre").await;
    let read = setup.chief.get_config().await.unwrap();
    let toml = read.toml.as_str();
    let start = toml.find("\n[playback]\n").expect("section written");
    let (head, tail) = toml.split_at(start);
    let key = format!("enabled = false\ncompanion_key = \"{KEY}\"");
    let tail = tail.replacen("enabled = true", &key, 1);
    let salon = "\ntype = \"voice\"\n";
    let tail = tail.replace(salon, &format!("{salon}launch = []\n"));
    let wanted = format!("{head}{tail}");

    let text = ConfigText::new(wanted.clone()).unwrap();
    let plan = setup.chief.plan_config(text.clone(), read.revision).await;
    let plan = plan.unwrap();
    let said: Vec<&str> = plan.changes.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(
        said,
        [
            "désactive la musique et les vidéos sur tout le serveur (aucun réglage n'est effacé)",
            "déclare le programme de musique d75a…511a",
            "modifie #salon : lancer musique et vidéos : admins seulement",
        ]
    );
    let modify = |change: &disvoice_protocol::ConfigChange| change.action == ChangeAction::Modify;
    assert!(plan.changes.iter().all(modify), "{:?}", plan.changes);
    let refuse = DeletionPolicy::Refuse;
    let applied = setup.chief.apply_config(text, read.revision, refuse).await;
    applied.unwrap();
    assert_eq!(next_switch(&mut member).await, OFF);
    let state = welcomed(address, "dave").await;
    assert_eq!(state.features.playback, OFF);
    assert!(!right(&state, "salon"));

    let invalid = wanted.replace(KEY, "secret");
    let line = |line: &str| line.starts_with("companion_key");
    let number = 1 + invalid.lines().position(line).unwrap();
    let base = revision(&mut setup.chief).await;
    let text = ConfigText::new(invalid).unwrap();
    let refused = setup.chief.plan_config(text, base).await.map(|_| ());
    let ErrorCode::InvalidConfig { line, message } = rejection(refused) else {
        panic!("malformed key accepted");
    };
    assert_eq!(line, Some(u32::try_from(number).unwrap()), "{message}");
    assert!(message.contains("64 caractères hexadécimaux"), "{message}");
    setup.server.shutdown().await;
}
