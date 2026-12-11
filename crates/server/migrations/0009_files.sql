-- Migration 0009 (V1.6): files of the messages (F229 to F238, F245).

-- Who may send files in a channel (F236): "everyone" by default, existing
-- channels included.
ALTER TABLE channels ADD COLUMN files TEXT NOT NULL DEFAULT 'everyone'
    CHECK (files IN ('everyone', 'admins', 'nobody'));

-- Contents on the disk, one per SHA-256 (`<data>/files/ab/abcd…`). `refs`
-- counts the uploads and attachments carrying it, kept by the triggers
-- below; a content at 0 is erased from the database, then from the disk, by
-- the server.
CREATE TABLE blobs (
    hash  TEXT PRIMARY KEY CHECK (length(hash) = 64),
    size  INTEGER NOT NULL CHECK (size > 0),
    refs  INTEGER NOT NULL DEFAULT 0 CHECK (refs >= 0)
) STRICT, WITHOUT ROWID;
CREATE INDEX blobs_unreferenced ON blobs (hash) WHERE refs = 0;

-- Pending uploads (F233): asked by `begin_upload`, received over HTTP, then
-- attached to a message or erased (10 minutes, end of the session,
-- `cancel_upload`). `session` is the serial of the session in the registry:
-- it only holds for one run of the server, and the table is emptied at each
-- start. An image always has a thumbnail, another file never.
-- AUTOINCREMENT: an identifier is never reused.
CREATE TABLE uploads (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    session         INTEGER NOT NULL CHECK (session > 0),
    channel_id      INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    name            TEXT NOT NULL CHECK (length(name) > 0),
    size            INTEGER NOT NULL CHECK (size > 0),
    format          TEXT CHECK (format IN ('png', 'jpeg', 'webp', 'gif')),
    width           INTEGER CHECK (width > 0),
    height          INTEGER CHECK (height > 0),
    thumbnail_size  INTEGER CHECK (thumbnail_size > 0),
    file_hash       TEXT REFERENCES blobs(hash),
    thumbnail_hash  TEXT REFERENCES blobs(hash),
    expires_at      INTEGER NOT NULL,
    CHECK ((format IS NULL) = (width IS NULL)
       AND (format IS NULL) = (height IS NULL)
       AND (format IS NULL) = (thumbnail_size IS NULL)),
    CHECK (format IS NOT NULL OR thumbnail_hash IS NULL)
) STRICT;
CREATE INDEX uploads_by_session ON uploads (user_id, session);
CREATE INDEX uploads_by_expiry ON uploads (expires_at);
-- Deleting a blob checks its foreign keys: without these indexes, each
-- `DELETE FROM blobs` would scan the tables.
CREATE INDEX uploads_by_file ON uploads (file_hash);
CREATE INDEX uploads_by_thumbnail ON uploads (thumbnail_hash);

-- Files attached to the messages (F30, F234): 5 at most, ordered by `rank`.
-- A message made of files only keeps `messages.body = ''` (a message text
-- always has at least one character): the column stays NOT NULL without
-- rebuilding the table. Its indexed words (F245) are those of its text
-- followed by the names of its files.
-- The identifier is the `FileId` of the protocol; AUTOINCREMENT: an erased
-- file never lends its identifier to another content. The kind (`format`,
-- dimensions) is the one declared by the sender, never read in the file
-- (F231).
CREATE TABLE attachments (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    message_id  INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    rank        INTEGER NOT NULL CHECK (rank BETWEEN 0 AND 4),
    name        TEXT NOT NULL CHECK (length(name) > 0),
    size        INTEGER NOT NULL CHECK (size > 0),
    format      TEXT CHECK (format IN ('png', 'jpeg', 'webp', 'gif')),
    width       INTEGER CHECK (width > 0),
    height      INTEGER CHECK (height > 0),
    blob        TEXT NOT NULL REFERENCES blobs(hash),
    thumbnail   TEXT REFERENCES blobs(hash),
    UNIQUE (message_id, rank),
    CHECK ((format IS NULL) = (width IS NULL)
       AND (format IS NULL) = (height IS NULL)
       AND (format IS NULL) = (thumbnail IS NULL))
) STRICT;
CREATE INDEX attachments_by_blob ON attachments (blob);
CREATE INDEX attachments_by_thumbnail ON attachments (thumbnail);

-- Reference counting. `hash IN (a, b)` counts only once a content that would
-- be both the file and its thumbnail: adding and removing stay symmetric.
-- Cascading deletions (message, channel) also go through these triggers.
CREATE TRIGGER attachments_after_insert AFTER INSERT ON attachments
BEGIN
    UPDATE blobs SET refs = refs + 1 WHERE hash IN (new.blob, new.thumbnail);
END;

CREATE TRIGGER attachments_after_delete AFTER DELETE ON attachments
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.blob, old.thumbnail);
END;

CREATE TRIGGER uploads_after_update AFTER UPDATE OF file_hash, thumbnail_hash ON uploads
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.file_hash, old.thumbnail_hash);
    UPDATE blobs SET refs = refs + 1 WHERE hash IN (new.file_hash, new.thumbnail_hash);
END;

CREATE TRIGGER uploads_after_delete AFTER DELETE ON uploads
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.file_hash, old.thumbnail_hash);
END;
