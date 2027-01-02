//! The databases of the published versions, as they were (F626, F632): this
//! version opens each of them, migrates it if it is older, and loses nothing of
//! what it holds.

mod common;
mod direct_common;
mod files_common;
mod frozen_common;
mod frozen_life;
mod mirror_common;
mod profile_common;
mod raw_common;
mod reaction_common;
mod support;

use std::path::Path;

use direct_common::list;
use disvoice_client_core::ConnectError;
use disvoice_protocol::{BanExpiry, ChannelId, ErrorCode, Status};
use disvoice_server::{DEFAULT_CONFIG, RunningServer};
use files_common::Session;
use frozen_common::{Frozen, frozen, lost, settings};
use frozen_life::{live, people, start_on_base, start_on_file, told, with_direct};
use mirror_common::Paths;
use profile_common::fetch_profile;
use rusqlite::{Connection, OpenFlags};

const DATABASE: &str = "disvoice.sqlite";

fn version(database: &Path) -> i64 {
    let read = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY);
    let version = read.unwrap();
    let version = version.query_row("PRAGMA user_version", [], |row| row.get(0));
    version.unwrap()
}

/// The annotated file of the version that made this database.
fn annotated(database: &Frozen) -> Frozen {
    let path = database.path.with_file_name("annotated.toml");
    let name = path.display().to_string();
    Frozen { name, path }
}

fn unread(session: &Session, channel: ChannelId) -> u64 {
    let mut unread = session.server.unread.iter();
    let found = unread.find(|unread| unread.channel_id == channel);
    found.map_or(0, |unread| unread.count)
}

/// What the three people find again on a server.
async fn check(server: &RunningServer, database: &Frozen, start: &str) {
    let name = format!("{}, {start} start", database.name);
    let [admin, member, banned] = people();
    let address = server.local_addr();
    let mut camille = Session::open(address, &admin, "camille").await;
    let mut sacha = Session::open(address, &member, "sacha").await;
    let channel = sacha.channel("entrée");
    let blocked = sacha.blocked.as_slice();
    assert_eq!(blocked.len(), 1, "{name}");
    assert_eq!(unread(&camille, channel), 1, "{name}");
    assert_eq!(unread(&sacha, channel), 0, "{name}");
    for session in [&mut camille, &mut sacha] {
        let expected = [
            "camille: [notes.txt, 10 bytes]",
            "camille: Très bien, merci. (edited)",
            "sacha: @camille, ça va ? (to camille)",
            "camille: Bonjour ! (pinned)",
            "👍 2",
        ];
        assert_eq!(told(session, channel).await, expected, "{name}");
    }
    let mut places = Vec::new();
    for conversation in list(&mut sacha).await.conversations {
        places.push(told(&mut sacha, conversation.parts().channel_id).await);
    }
    places.sort();
    assert_eq!(
        places,
        [["camille: bienvenue"], ["sacha: entre nous"]],
        "{name}"
    );

    let profile = fetch_profile(&mut camille, sacha.user_id).await.unwrap();
    let tagline = profile.tagline.as_ref().map(|tagline| tagline.as_str());
    assert_eq!(tagline, Some("de retour lundi"), "{name}");
    assert_eq!(profile.status, Some(Status::Online), "{name}");
    let links = profile.links.as_slice().iter();
    let links: Vec<_> = links.map(|link| link.handle.as_str()).collect();
    assert_eq!(links, ["sacha-exemple"], "{name}");
    let roles = sacha.server.roles.list.as_slice().iter();
    let held = roles.filter(|role| profile.standing.roles.as_slice().contains(&role.id));
    let held: Vec<_> = held.map(|role| role.name.as_str()).collect();
    assert_eq!(held, ["Habitués"], "{name}");

    let refused = banned.connect(address, "alex", None).await.err().unwrap();
    let forever = ErrorCode::Banned {
        expiry: BanExpiry::Permanent,
    };
    assert!(
        matches!(&refused, ConnectError::Rejected(error) if *error == forever),
        "{name}: {refused}"
    );
}

/// The settings of a server, all those of its first file.
async fn check_settings(server: &RunningServer, database: &Frozen) {
    let [admin, ..] = people();
    let address = server.local_addr();
    let mut chief = admin.connect(address, "camille", None).await.unwrap();
    let state = settings(chief.get_config().await.unwrap().toml.as_str());
    let mut expected = settings(&with_direct(&annotated(database).text(&admin, 0)));
    // Each installation has its own.
    expected.retain(|at, _| !at.starts_with("network."));
    let lost = lost(&expected, &state);
    assert!(lost.is_empty(), "{}: {lost:#?}", database.name);
    chief.close().await.unwrap();
}

#[tokio::test]
async fn a_database_of_a_published_version_keeps_all_that_it_holds() {
    let databases = frozen(DATABASE);
    assert!(!databases.is_empty());
    for database in databases {
        let data = tempfile::tempdir().unwrap();
        let copy = data.path().join(DATABASE);
        std::fs::copy(&database.path, &copy).unwrap();
        for start in ["first", "second"] {
            let server = start_on_base(data.path()).await;
            check(&server, &database, start).await;
            check_settings(&server, &database).await;
            server.shutdown().await;
        }
        let older = version(&database.path) < version(&copy);
        let copies = std::fs::read_dir(data.path().join("backups"));
        let copies = copies.map_or(0, |copies| copies.count());
        assert_eq!(copies, usize::from(older), "{}", database.name);
    }
}

/// No stable version goes out without its files: one frozen database has the
/// tables of this version, and one frozen file is the one it provides.
#[tokio::test]
async fn a_stable_version_is_frozen() {
    let stable = !env!("CARGO_PKG_VERSION").contains('-');
    let data = tempfile::tempdir().unwrap();
    start_on_base(data.path()).await.shutdown().await;
    let current = version(&data.path().join(DATABASE));
    let databases = frozen(DATABASE);
    let base = databases.iter().any(|base| version(&base.path) == current);
    let files = frozen("disvoice.toml");
    let file = files.iter().any(|file| {
        let text = std::fs::read_to_string(&file.path).unwrap();
        text.replace("\r\n", "\n") == DEFAULT_CONFIG.replace("\r\n", "\n")
    });
    assert!(
        (base && file) || !stable,
        "database frozen: {base}, provided file frozen: {file}. Run scripts/freeze.sh before a \
         stable version (docs/WORKFLOW.md, \"Publier\")"
    );
}

/// Writes the files of the version named by `FREEZE`: `scripts/freeze.sh` runs
/// it. The annotated file is written by hand; that of the version before is
/// taken to start with.
#[tokio::test]
#[ignore = "writes the reference files: run by scripts/freeze.sh"]
async fn freeze() {
    let version = std::env::var("FREEZE").expect("FREEZE names the version");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/frozen");
    let folder = folder.join(version);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("disvoice.toml"), DEFAULT_CONFIG).unwrap();
    let file = folder.join("annotated.toml");
    if !file.exists() {
        let last = frozen("annotated.toml").pop().unwrap();
        std::fs::copy(last.path, &file).unwrap();
    }

    let database = Frozen {
        name: folder.display().to_string(),
        path: folder.join(DATABASE),
    };
    let paths = Paths::new();
    let [admin, ..] = people();
    let text = annotated(&database).text(&admin, 0);
    // All is on, for the time of this life.
    paths.write(&text.replace("= false", "= true"));
    let server = start_on_file(&paths).await;
    live(&server).await;
    server.shutdown().await;
    // Then as the file says, in the one where the server wrote its identifiers.
    let off = text.lines().filter(|line| line.contains("= false"));
    let written = off.fold(paths.read(), |file, line| {
        file.replace(&line.replace("= false", "= true"), line)
    });
    paths.write(&with_direct(&written));
    start_on_file(&paths).await.shutdown().await;

    let _ = std::fs::remove_file(&database.path);
    let made = Connection::open(paths.data.join(DATABASE)).unwrap();
    let target = database.path.to_str().unwrap();
    made.execute("VACUUM INTO ?1", [target]).unwrap();
}
