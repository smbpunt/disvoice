-- Migration 0016 (V1.7): profile pictures (F297 to F303).

-- Picture of a member: its content (`blobs`), its public identifier
-- (`AvatarId`: 32 random hexadecimal characters, drawn at each new picture,
-- that tell nothing of the content) and its size. All three or none. The
-- content is referenced by the trigger below, like a file of a message
-- (users are never deleted);
-- no cleanup nor retention ever reads this column.
ALTER TABLE users ADD COLUMN avatar TEXT CHECK (avatar IS NULL OR length(avatar) = 64);
ALTER TABLE users ADD COLUMN avatar_id TEXT CHECK (avatar_id IS NULL OR length(avatar_id) = 32);
ALTER TABLE users ADD COLUMN avatar_size INTEGER
    CHECK ((avatar_size IS NULL OR avatar_size BETWEEN 1 AND 262144)
       AND (avatar IS NULL) = (avatar_id IS NULL)
       AND (avatar IS NULL) = (avatar_size IS NULL));
CREATE UNIQUE INDEX users_by_avatar_id ON users (avatar_id);
CREATE INDEX users_by_avatar ON users (avatar);

CREATE TRIGGER users_after_avatar AFTER UPDATE OF avatar ON users
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash = old.avatar;
    UPDATE blobs SET refs = refs + 1 WHERE hash = new.avatar;
END;

-- Pending uploads are rebuilt: an upload now says what it is for
-- (`target`: a channel, the GIF library or a profile picture, F298), and
-- the server notes what the twelve first bytes of its file say
-- (`file_signature`: GIF, PNG, JPEG or WebP; NULL for anything else or
-- before reception). No upload survives a stop: emptying the table first
-- lets its triggers give back the references of the contents it held.
DELETE FROM uploads;
DROP TABLE uploads;

CREATE TABLE uploads (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    session         INTEGER NOT NULL CHECK (session > 0),
    target          TEXT NOT NULL CHECK (target IN ('channel', 'gif_library', 'avatar')),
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
    -- A profile picture is a square image without thumbnail; another image
    -- always has one, another file never.
    CHECK ((format IS NULL) = (width IS NULL) AND (format IS NULL) = (height IS NULL)),
    CHECK (target <> 'avatar'
           OR (format IS NOT NULL AND format IN ('png', 'jpeg', 'webp') AND width = height
               AND size <= 262144 AND thumbnail_size IS NULL)),
    CHECK (target = 'avatar' OR (format IS NULL) = (thumbnail_size IS NULL)),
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
