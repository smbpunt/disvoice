-- Migration 0011 (V1.6): GIF library of the server (F248 to F254).

-- Is the library enabled (F252)? Enabled by default.
ALTER TABLE settings ADD COLUMN gif_library TEXT NOT NULL DEFAULT 'enabled'
    CHECK (gif_library IN ('enabled', 'disabled'));

-- Pending uploads are rebuilt: an upload now goes to a channel or to the
-- library (`channel_id` NULL, `import_gif`, F251), and the server notes
-- whether its file starts with a GIF signature (`file_gif`, the six first
-- bytes, F249). No upload survives a stop: emptying the table first lets
-- its triggers give back the references of the contents it held.
DELETE FROM uploads;
DROP TABLE uploads;

CREATE TABLE uploads (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    session         INTEGER NOT NULL CHECK (session > 0),
    -- NULL: an upload for the GIF library.
    channel_id      INTEGER REFERENCES channels(id) ON DELETE CASCADE,
    name            TEXT NOT NULL CHECK (length(name) > 0),
    size            INTEGER NOT NULL CHECK (size > 0),
    format          TEXT CHECK (format IN ('png', 'jpeg', 'webp', 'gif')),
    width           INTEGER CHECK (width > 0),
    height          INTEGER CHECK (height > 0),
    thumbnail_size  INTEGER CHECK (thumbnail_size > 0),
    file_hash       TEXT REFERENCES blobs(hash),
    thumbnail_hash  TEXT REFERENCES blobs(hash),
    file_gif        INTEGER NOT NULL DEFAULT 0 CHECK (file_gif IN (0, 1)),
    expires_at      INTEGER NOT NULL,
    CHECK ((format IS NULL) = (width IS NULL)
       AND (format IS NULL) = (height IS NULL)
       AND (format IS NULL) = (thumbnail_size IS NULL)),
    CHECK (format IS NOT NULL OR thumbnail_hash IS NULL),
    CHECK (file_hash IS NOT NULL OR file_gif = 0)
) STRICT;
CREATE INDEX uploads_by_session ON uploads (user_id, session);
CREATE INDEX uploads_by_expiry ON uploads (expires_at);
CREATE INDEX uploads_by_file ON uploads (file_hash);
CREATE INDEX uploads_by_thumbnail ON uploads (thumbnail_hash);

CREATE TRIGGER uploads_after_update AFTER UPDATE OF file_hash, thumbnail_hash ON uploads
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.file_hash, old.thumbnail_hash);
    UPDATE blobs SET refs = refs + 1 WHERE hash IN (new.file_hash, new.thumbnail_hash);
END;

CREATE TRIGGER uploads_after_delete AFTER DELETE ON uploads
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.file_hash, old.thumbnail_hash);
END;

-- GIFs of the library (F249 to F251). `public_id` is the `GifId` of the
-- protocol: 32 random hexadecimal characters, drawn at entry, that tell
-- nothing of the file, its content or its rank. `hash` is the content of
-- the GIF, one entry per content; a removed GIF keeps its row (and its
-- `hash`, without referencing it) so that it does not come back by itself.
-- A GIF in the library references its file and its thumbnail (`refs` of
-- `blobs`, by the triggers below) as long as it is not removed: its contents
-- outlive the messages that brought them (F253). The kind (dimensions) is
-- the one declared by the sender, never read in the file (a GIF of the drop
-- folder, F274: a fixed thumbnail and 240 x 240).
CREATE TABLE gifs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    public_id   TEXT NOT NULL UNIQUE CHECK (length(public_id) = 32),
    name        TEXT NOT NULL CHECK (length(name) > 0),
    hash        TEXT NOT NULL UNIQUE CHECK (length(hash) = 64),
    thumbnail   TEXT NOT NULL CHECK (length(thumbnail) = 64),
    size        INTEGER NOT NULL CHECK (size > 0),
    width       INTEGER NOT NULL CHECK (width > 0),
    height      INTEGER NOT NULL CHECK (height > 0),
    sends       INTEGER NOT NULL DEFAULT 0 CHECK (sends >= 0),
    removed     INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1))
) STRICT;
-- "Most sent" first (F250), then by identifier: the order of the pages.
CREATE INDEX gifs_by_sends ON gifs (removed, sends DESC, public_id);

CREATE TRIGGER gifs_after_insert AFTER INSERT ON gifs WHEN new.removed = 0
BEGIN
    UPDATE blobs SET refs = refs + 1 WHERE hash IN (new.hash, new.thumbnail);
END;

CREATE TRIGGER gifs_after_update AFTER UPDATE OF removed, hash, thumbnail ON gifs
BEGIN
    UPDATE blobs SET refs = refs - 1
        WHERE old.removed = 0 AND hash IN (old.hash, old.thumbnail);
    UPDATE blobs SET refs = refs + 1
        WHERE new.removed = 0 AND hash IN (new.hash, new.thumbnail);
END;

CREATE TRIGGER gifs_after_delete AFTER DELETE ON gifs WHEN old.removed = 0
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.hash, old.thumbnail);
END;
