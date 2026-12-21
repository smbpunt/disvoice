-- Migration 0021 (V1.9): link previews of the messages (F381 to F428).

-- One preview per message at most (F382), leaving with it. `shown`: the
-- preview goes with the message; `removed` (F394, F395): only the link and
-- the state stay, so that a removed preview never comes back, not even by
-- reuse (F392, F397). No address read in a page is kept (F417): `url` is the
-- link as written in the message, `address` its normalized form, `host` its
-- host, `loaded_at` the date of the load the preview comes from (kept when
-- it is reused). `kind` is `page`, `video` or `image`.
-- Pictures (F388): a public identifier drawn at random for each preview,
-- the content (`blobs`, referenced by the triggers below) and its sides,
-- all four or none. A card may have a thumbnail; a direct link to an image
-- has a thumbnail and a displayed picture.
CREATE TABLE link_previews (
    message_id        INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
    state             TEXT NOT NULL CHECK (state IN ('shown', 'removed')),
    url               TEXT NOT NULL CHECK (length(url) > 0),
    address           TEXT,
    host              TEXT,
    kind              TEXT CHECK (kind IN ('page', 'video', 'image')),
    site_name         TEXT,
    title             TEXT,
    description       TEXT,
    author            TEXT,
    loaded_at         INTEGER,
    thumbnail_id      TEXT UNIQUE CHECK (length(thumbnail_id) BETWEEN 1 AND 64),
    thumbnail_hash    TEXT REFERENCES blobs(hash),
    thumbnail_width   INTEGER CHECK (thumbnail_width BETWEEN 1 AND 400),
    thumbnail_height  INTEGER CHECK (thumbnail_height BETWEEN 1 AND 400),
    picture_id        TEXT UNIQUE CHECK (length(picture_id) BETWEEN 1 AND 64),
    picture_hash      TEXT REFERENCES blobs(hash),
    picture_width     INTEGER CHECK (picture_width BETWEEN 1 AND 1600),
    picture_height    INTEGER CHECK (picture_height BETWEEN 1 AND 1600),
    CHECK ((thumbnail_id IS NULL) = (thumbnail_hash IS NULL)
       AND (thumbnail_id IS NULL) = (thumbnail_width IS NULL)
       AND (thumbnail_id IS NULL) = (thumbnail_height IS NULL)),
    CHECK ((picture_id IS NULL) = (picture_hash IS NULL)
       AND (picture_id IS NULL) = (picture_width IS NULL)
       AND (picture_id IS NULL) = (picture_height IS NULL)),
    -- A removed preview keeps its link and its state only.
    CHECK (state = 'shown'
           OR (address IS NULL AND host IS NULL AND kind IS NULL AND site_name IS NULL
               AND title IS NULL AND description IS NULL AND author IS NULL
               AND loaded_at IS NULL AND thumbnail_id IS NULL AND picture_id IS NULL)),
    CHECK (state = 'removed'
           OR (address IS NOT NULL AND host IS NOT NULL AND kind IS NOT NULL
               AND loaded_at IS NOT NULL)),
    CHECK (kind IS NOT 'page'
           OR (title IS NOT NULL AND author IS NULL AND picture_id IS NULL)),
    CHECK (kind IS NOT 'video'
           OR (title IS NOT NULL AND site_name IS NULL AND description IS NULL
               AND picture_id IS NULL)),
    CHECK (kind IS NOT 'image'
           OR (thumbnail_id IS NOT NULL AND picture_id IS NOT NULL AND site_name IS NULL
               AND title IS NULL AND description IS NULL AND author IS NULL))
) STRICT;

-- Reuse over 24 hours (F392): the newest shown preview of the same link.
CREATE INDEX link_previews_by_address ON link_previews (address, loaded_at)
    WHERE state = 'shown';
-- Deleting a blob checks its foreign keys: without these indexes, each
-- `DELETE FROM blobs` would scan the table.
CREATE INDEX link_previews_by_thumbnail ON link_previews (thumbnail_hash);
CREATE INDEX link_previews_by_picture ON link_previews (picture_hash);

-- Reference counting, like the files of the messages (migration 0009):
-- `hash IN (a, b)` counts only once a content that would be both pictures.
-- Cascading deletions (message, channel, conversation) go through them too.
CREATE TRIGGER link_previews_after_insert AFTER INSERT ON link_previews
BEGIN
    UPDATE blobs SET refs = refs + 1 WHERE hash IN (new.thumbnail_hash, new.picture_hash);
END;

CREATE TRIGGER link_previews_after_update
AFTER UPDATE OF thumbnail_hash, picture_hash ON link_previews
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.thumbnail_hash, old.picture_hash);
    UPDATE blobs SET refs = refs + 1 WHERE hash IN (new.thumbnail_hash, new.picture_hash);
END;

CREATE TRIGGER link_previews_after_delete AFTER DELETE ON link_previews
BEGIN
    UPDATE blobs SET refs = refs - 1 WHERE hash IN (old.thumbnail_hash, old.picture_hash);
END;
