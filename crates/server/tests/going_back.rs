//! Going back to an older server once the database was migrated: the advice of
//! the refusal (F630), followed to the letter, gives a server that starts.

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_server::StartError;
use mirror_common::{Paths, channel_block, has_channel, mirror_file, start_mirrored, try_start};
use rusqlite::Connection;

/// The more recent server added an option to the file, hence to the last
/// synchronized version, and migrated the database after copying it.
#[tokio::test]
async fn the_advice_followed_gives_a_server_that_starts() {
    let paths = Paths::new();
    let block = channel_block(None, "accueil", "text");
    paths.write(&mirror_file(&Client::new(), &block));
    start_mirrored(&paths).await.shutdown().await;
    let old = paths.read();
    let (database, synced) = (
        paths.data.join("disvoice.sqlite"),
        paths.data.join("disvoice.synced.toml"),
    );
    let connection = Connection::open(&database).unwrap();
    let version = |connection: &Connection| -> i64 {
        let read = connection.query_row("PRAGMA user_version", [], |row| row.get(0));
        read.unwrap()
    };
    let known = version(&connection);
    let copy = format!("before-migration-20270101T000000.000Z-000-v{known}.sqlite");
    let copy = paths.data.join("backups").join(copy);
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    connection
        .execute("VACUUM INTO ?1", [copy.to_str().unwrap()])
        .unwrap();
    connection
        .pragma_update(None, "user_version", known + 1)
        .unwrap();
    connection.close().unwrap();
    let newer = old.replace("max_users = 20", "max_users = 20\nlater_option = true");
    paths.write(&newer);
    std::fs::write(&synced, &newer).unwrap();

    let Err(StartError::Store(error)) = try_start(&paths, None).await else {
        panic!("refusal of the database expected");
    };
    let error = error.to_string();
    assert!(error.contains(&copy.display().to_string()), "{error}");
    assert!(
        error.contains("(disvoice.toml) the options that the more recent"),
        "{error}"
    );

    // The database alone is not enough: the options are named.
    std::fs::remove_file(&database).unwrap();
    std::fs::copy(&copy, &database).unwrap();
    let Err(StartError::Config(error)) = try_start(&paths, None).await else {
        panic!("refusal of the file expected");
    };
    assert!(error.contains("« later_option »"), "{error}");

    paths.write(&old);
    start_mirrored(&paths).await.shutdown().await;
    assert!(has_channel(&paths.read(), 1));
    assert!(
        !std::fs::read_to_string(&synced)
            .unwrap()
            .contains("later_option")
    );
}
