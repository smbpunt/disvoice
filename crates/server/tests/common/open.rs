//! The server of the tests that are not about the visitors (F602), here and in
//! the other crates: whoever arrives there sees the members.

use disvoice_server::{RunningServer, ServerOptions, StartError};

/// Starts a server; on a new database, « Tout le monde » sees the members.
/// Written beside the server, this counts from the first arrival on.
pub async fn start(options: ServerOptions) -> Result<RunningServer, StartError> {
    let database = options.data_dir.join("disvoice.sqlite");
    let is_new = !database.exists();
    let server = disvoice_server::start(options).await?;
    if is_new {
        let file = rusqlite::Connection::open(database).expect("database");
        // The third role of every server.
        let given = "INSERT OR IGNORE INTO role_rights (role_id, right) VALUES (3, 'see_members')";
        file.execute_batch(given).expect("right given");
    }
    Ok(server)
}
