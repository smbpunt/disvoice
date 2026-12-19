-- Migration 0020 (V1.8): picture of the server (F361 to F367).

-- `server_photo` of the file: the picture is shown and may be changed
-- (F366, F367). Disabling erases nothing.
ALTER TABLE settings ADD COLUMN server_photo TEXT NOT NULL DEFAULT 'enabled'
    CHECK (server_photo IN ('enabled', 'disabled'));

-- The picture itself, like that of a member (migration 0016): its content
-- (`blobs`), its public identifier (`AvatarId`, drawn at each new picture)
-- and its size. All three or none. The content is referenced by the trigger
-- below: it leaves the disk with its last reference, never through a
-- cleanup or the retention (F365).
ALTER TABLE settings ADD COLUMN photo TEXT CHECK (photo IS NULL OR length(photo) = 64);
ALTER TABLE settings ADD COLUMN photo_id TEXT CHECK (photo_id IS NULL OR length(photo_id) = 32);
ALTER TABLE settings ADD COLUMN photo_size INTEGER
    CHECK ((photo_size IS NULL OR photo_size BETWEEN 1 AND 262144)
       AND (photo IS NULL) = (photo_id IS NULL)
       AND (photo IS NULL) = (photo_size IS NULL));

CREATE TRIGGER settings_after_photo AFTER UPDATE OF photo ON settings
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash = old.photo;
    UPDATE blobs SET refs = refs + 1 WHERE hash = new.photo;
END;

-- Pending uploads are rebuilt to accept the target `server_photo` (F361),
-- held to the shape of a profile picture. No upload survives a stop:
-- emptying the table first lets its triggers give back the references of
-- the contents it held.
DELETE FROM uploads;
DROP TABLE uploads;

CREATE TABLE uploads (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    session         INTEGER NOT NULL CHECK (session > 0),
    target          TEXT NOT NULL
                    CHECK (target IN ('channel', 'gif_library', 'avatar', 'server_photo')),
    channel_id      INTEGER REFERENCES channels(id) ON DELETE CASCADE,
    name            TEXT NOT NULL CHECK (length(name) > 0),
    size            INTEGER NOT NULL CHECK (size > 0),
    format          TEXT CHECK (format IN ('png', 'jpeg', 'webp', 'gif')),
    width           INTEGER CHECK (width > 0),
    height          INTEGER CHECK (height > 0),
    thumbnail_size  INTEGER CHECK (thumbnail_size > 0),
    file_hash       TEXT REFERENCES blobs(hash),
    thumbnail_hash  TEXT REFERENCES blobs(hash),
    file_signature  TEXT CHECK (file_signature IN ('gif', 'png', 'jpeg', 'webp')),
    expires_at      INTEGER NOT NULL,
    CHECK ((target = 'channel') = (channel_id IS NOT NULL)),
    -- A picture (of a member or of the server) is a square image without
    -- thumbnail; another image always has one, another file never.
    CHECK ((format IS NULL) = (width IS NULL) AND (format IS NULL) = (height IS NULL)),
    CHECK (target NOT IN ('avatar', 'server_photo')
           OR (format IS NOT NULL AND format IN ('png', 'jpeg', 'webp') AND width = height
               AND size <= 262144 AND thumbnail_size IS NULL)),
    CHECK (target IN ('avatar', 'server_photo') OR (format IS NULL) = (thumbnail_size IS NULL)),
    CHECK (thumbnail_size IS NOT NULL OR thumbnail_hash IS NULL),
    CHECK (file_hash IS NOT NULL OR file_signature IS NULL)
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
