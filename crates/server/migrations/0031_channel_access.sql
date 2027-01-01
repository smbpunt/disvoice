-- Migration 0031 (V1.16): since when everyone reads each channel (F54, F608),
-- instead of one date for the whole server.
--
-- A row as long as the person sees the channel, whatever its history: nothing
-- at or under `floor_message_id` is readable « since arrival », nor ever
-- unread. Without a row, nothing is readable. It gives no right.
CREATE TABLE channel_access (
    channel_id       INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    user_id          INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    floor_message_id INTEGER NOT NULL CHECK (floor_message_id >= 0),
    PRIMARY KEY (channel_id, user_id)
) STRICT, WITHOUT ROWID;

-- Everyone keeps their old date, for a moment: opening the database takes the
-- rows away from those who do not see the channel, all but the admins on a
-- server that had no roles (X193).
INSERT INTO channel_access (channel_id, user_id, floor_message_id)
    SELECT c.id, u.id, u.history_floor FROM channels c CROSS JOIN users u
    WHERE c.place = 'layout';

ALTER TABLE users DROP COLUMN history_floor;

-- A ban takes the access to the channels away. Nothing happens at its end: the
-- access starts again when the person comes back (`ended`), or when the ban is
-- lifted.
ALTER TABLE bans ADD COLUMN ended INTEGER NOT NULL DEFAULT 0 CHECK (ended IN (0, 1));
UPDATE bans SET ended = 1 WHERE expires_at <= CAST(unixepoch('subsec') * 1000 AS INTEGER);
