//! The real schema (migrations 0001 to 0016, read from the server sources)
//! plus the schema planned for migration 0017.

use std::path::Path;

use anyhow::Result;
use rusqlite::Connection;

/// Migrations of the server, in order. 0008 and 0014 have a Rust step that
/// only rewrites existing rows: on an empty database it does nothing.
const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/0001_initial.sql"),
    include_str!("../../migrations/0002_channel_policies.sql"),
    include_str!("../../migrations/0003_keys_and_settings.sql"),
    include_str!("../../migrations/0004_voice_and_mentions.sql"),
    include_str!("../../migrations/0005_channel_formatting.sql"),
    include_str!("../../migrations/0006_replies.sql"),
    include_str!("../../migrations/0007_reactions_and_pins.sql"),
    include_str!("../../migrations/0008_search_index.sql"),
    include_str!("../../migrations/0009_files.sql"),
    include_str!("../../migrations/0010_storage.sql"),
    include_str!("../../migrations/0011_gifs.sql"),
    include_str!("../../migrations/0012_storage_alert.sql"),
    include_str!("../../migrations/0013_messages_by_author.sql"),
    include_str!("../../migrations/0014_mention_spans.sql"),
    include_str!("../../migrations/0015_profile_parts.sql"),
    include_str!("../../migrations/0016_avatars.sql"),
];

/// Schema planned for 0017: conversations are chat places, one row of
/// `channels` each, never read by the layout.
pub(crate) const SCHEMA_0017: &str = "
ALTER TABLE channels ADD COLUMN place TEXT NOT NULL DEFAULT 'layout'
    CHECK (place IN ('layout', 'direct', 'group'));

CREATE TABLE conversations (
    channel_id     INTEGER PRIMARY KEY REFERENCES channels(id) ON DELETE CASCADE,
    kind           TEXT NOT NULL CHECK (kind IN ('direct', 'group')),
    name           TEXT CHECK (name IS NULL OR length(name) BETWEEN 1 AND 64),
    manager_id     INTEGER REFERENCES users(id),
    created_at     INTEGER NOT NULL,
    last_activity  INTEGER NOT NULL,
    low_user_id    INTEGER REFERENCES users(id),
    high_user_id   INTEGER REFERENCES users(id),
    CHECK ((kind = 'direct') = (low_user_id IS NOT NULL)
       AND (kind = 'direct') = (high_user_id IS NOT NULL)),
    CHECK (low_user_id < high_user_id),
    CHECK (kind = 'group' OR (name IS NULL AND manager_id IS NULL)),
    CHECK (kind = 'direct' OR manager_id IS NOT NULL)
) STRICT;
CREATE UNIQUE INDEX conversations_by_pair ON conversations (low_user_id, high_user_id)
    WHERE low_user_id IS NOT NULL;

CREATE TABLE conversation_members (
    user_id                 INTEGER NOT NULL REFERENCES users(id),
    channel_id              INTEGER NOT NULL REFERENCES conversations(channel_id) ON DELETE CASCADE,
    joined_at               INTEGER NOT NULL,
    floor_message_id        INTEGER NOT NULL DEFAULT 0 CHECK (floor_message_id >= 0),
    hidden                  INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    published_read_message_id INTEGER NOT NULL DEFAULT 0
        CHECK (published_read_message_id >= 0),
    PRIMARY KEY (user_id, channel_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX conversation_members_by_conversation ON conversation_members (channel_id);

CREATE INDEX channels_in_layout ON channels (category_id, position) WHERE place = 'layout';
";

/// Partial index of the layout, part of 0017; dropped and rebuilt by
/// measure (e).
pub(crate) const LAYOUT_INDEX: &str =
    "CREATE INDEX channels_in_layout ON channels (category_id, position) WHERE place = 'layout'";

/// Opens `path` like the server does and builds the schema, 0017 included.
pub(crate) fn create(path: &Path) -> Result<Connection> {
    let connection = open(path)?;
    for sql in MIGRATIONS.iter().chain([&SCHEMA_0017]) {
        connection.execute_batch(&format!("BEGIN; {sql} COMMIT;"))?;
    }
    Ok(connection)
}

/// Opens an existing database with the pragmas of the server.
pub(crate) fn open(path: &Path) -> Result<Connection> {
    let connection = Connection::open(path)?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    Ok(connection)
}
