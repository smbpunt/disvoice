-- Migration 0025 (V1.13): theme of the server (F506, F507, F512).

-- At most one row: no row, no theme. `theme_id` is drawn at each import;
-- `theme_values` is the file of the theme as its author wrote it, checked
-- by `crates/theme` when it came in, never again: a theme of an older format
-- stays (F513). The background image is all there or not at all; its content
-- is referenced by the triggers below: it leaves the disk with its last
-- reference, never through a cleanup or the retention (F512).
CREATE TABLE server_theme (
    id                 INTEGER PRIMARY KEY CHECK (id = 1),
    theme_id           TEXT NOT NULL CHECK (length(theme_id) = 32),
    theme_values       TEXT NOT NULL
                       CHECK (length(CAST(theme_values AS BLOB)) BETWEEN 1 AND 16384),
    background         TEXT REFERENCES blobs(hash),
    background_size    INTEGER CHECK (background_size BETWEEN 1 AND 1048576),
    background_format  TEXT CHECK (background_format IN ('png', 'jpeg')),
    background_width   INTEGER CHECK (background_width BETWEEN 1 AND 2560),
    background_height  INTEGER CHECK (background_height BETWEEN 1 AND 2560),
    CHECK ((background IS NULL) = (background_size IS NULL)
       AND (background IS NULL) = (background_format IS NULL)
       AND (background IS NULL) = (background_width IS NULL)
       AND (background IS NULL) = (background_height IS NULL)),
    CHECK (background IS NULL OR background_width * background_height <= 3686400)
) STRICT;

CREATE TRIGGER server_theme_after_insert AFTER INSERT ON server_theme
BEGIN
    UPDATE blobs SET refs = refs + 1 WHERE hash = new.background;
END;

CREATE TRIGGER server_theme_after_update AFTER UPDATE OF background ON server_theme
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash = old.background;
    UPDATE blobs SET refs = refs + 1 WHERE hash = new.background;
END;

CREATE TRIGGER server_theme_after_delete AFTER DELETE ON server_theme
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash = old.background;
END;

-- Pending uploads are rebuilt to accept the target `theme_background`, held
-- to the shape of a background image. The rows are copied as they are: an
-- insertion counts no reference and dropping a table fires no trigger, so
-- the references of their contents stay right.
CREATE TABLE new_uploads (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    session         INTEGER NOT NULL CHECK (session > 0),
    target          TEXT NOT NULL
                    CHECK (target IN ('channel', 'gif_library', 'avatar', 'server_photo',
                                      'theme_background')),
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
    -- thumbnail, a background image has no thumbnail either; another image
    -- always has one, another file never.
    CHECK ((format IS NULL) = (width IS NULL) AND (format IS NULL) = (height IS NULL)),
    CHECK (target NOT IN ('avatar', 'server_photo')
           OR (format IS NOT NULL AND format IN ('png', 'jpeg', 'webp') AND width = height
               AND size <= 262144 AND thumbnail_size IS NULL)),
    CHECK (target <> 'theme_background'
           OR (format IS NOT NULL AND format IN ('png', 'jpeg') AND width <= 2560
               AND height <= 2560 AND width * height <= 3686400 AND size <= 1048576
               AND thumbnail_size IS NULL)),
    CHECK (target IN ('avatar', 'server_photo', 'theme_background')
           OR (format IS NULL) = (thumbnail_size IS NULL)),
    CHECK (thumbnail_size IS NOT NULL OR thumbnail_hash IS NULL),
    CHECK (file_hash IS NOT NULL OR file_signature IS NULL)
) STRICT;
INSERT INTO new_uploads (id, user_id, session, target, channel_id, name, size, format, width,
                         height, thumbnail_size, file_hash, thumbnail_hash, file_signature,
                         expires_at)
SELECT id, user_id, session, target, channel_id, name, size, format, width, height,
       thumbnail_size, file_hash, thumbnail_hash, file_signature, expires_at
FROM uploads;
DROP TABLE uploads;
ALTER TABLE new_uploads RENAME TO uploads;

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
