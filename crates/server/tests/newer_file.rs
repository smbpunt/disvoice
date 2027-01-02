//! A configuration file written by a more recent server (F630): refused before
//! the database is opened, and nothing is written. A more recent database:
//! `upgrade.rs`.

mod common;
mod frozen_common;
mod mirror_common;
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::Client;
use disvoice_server::StartError;
use frozen_common::{VERSION_30, someone};
use mirror_common::{Paths, channel_block, log_until, mirror_file, start_mirrored, try_start};

/// Every file and folder under `folder`, with the content of the files.
fn content(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(content(&path));
            found.insert(path, None);
        } else {
            let bytes = std::fs::read(&path).unwrap();
            found.insert(path, Some(bytes));
        }
    }
    found
}

/// The startup refused, as its admin reads it.
async fn refusal(paths: &Paths) -> String {
    match try_start(paths, None).await {
        Err(StartError::Config(error)) => error,
        Err(error) => panic!("refusal of the file expected: {error}"),
        Ok(_) => panic!("refusal expected, server started"),
    }
}

/// F630: again and again, as Docker restarts it: an older database is neither
/// copied nor migrated for nothing. The file put back in its version starts the
/// server.
#[tokio::test]
async fn a_more_recent_file_stops_the_startup_before_any_write() {
    let paths = Paths::new();
    let block = channel_block(None, "accueil", "text");
    paths.write(&mirror_file(&someone(1), &block));
    start_mirrored(&paths).await.shutdown().await;
    // A startup would copy this one, then migrate it.
    std::fs::copy(VERSION_30, paths.data.join("disvoice.sqlite")).unwrap();
    let text = paths.read();
    paths.write(&text.replace("config_version = 3", "config_version = 4\nlater = true"));
    let before = content(paths.dir.path());
    for _ in 0..3 {
        let refused = refusal(&paths).await;
        let file = paths.file.display().to_string();
        for expected in [
            file.as_str(),
            "format version 4",
            "versions up to 3",
            "Update the server, or put back",
        ] {
            assert!(refused.contains(expected), "{refused}");
        }
        assert!(content(paths.dir.path()) == before, "something was written");
    }
    assert_eq!(paths.backups(), 0);

    paths.write(&text);
    start_mirrored(&paths).await.shutdown().await;
    assert!(paths.backups() > 0, "copied, then migrated, now");
}

/// F630: on a new server, nothing is created beside it. While a server runs, it
/// is ignored like an invalid file, and the logs say what to do.
#[tokio::test]
async fn a_more_recent_file_creates_nothing() {
    let paths = Paths::new();
    let text = mirror_file(&Client::new(), "");
    let newer = text.replace("config_version = 3", "config_version = 12");
    paths.write(&newer);
    let refused = refusal(&paths).await;
    assert!(refused.contains("format version 12"), "{refused}");
    assert!(!paths.data.exists());
    assert_eq!(paths.read(), newer);

    paths.write(&text);
    let server = start_mirrored(&paths).await;
    paths.write(&newer);
    let file = format!("{} invalid", paths.file.display());
    let line = log_until(|line| line.contains(&file)).await;
    assert!(line.contains("mettre ce serveur à jour"), "{line}");
    server.shutdown().await;
    assert_eq!(paths.read(), newer);
}
