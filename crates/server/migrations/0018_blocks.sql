-- Migration 0018 (V1.8): blocking, refusal of the direct messages and the
-- switches of the server (F335 to F340, F367).

-- A member blocks another, by identity (never by nickname, F335): 100 at
-- most per member, checked by the server. Nobody blocks themselves.
CREATE TABLE blocks (
    user_id     INTEGER NOT NULL REFERENCES users(id),
    blocked_id  INTEGER NOT NULL REFERENCES users(id),
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (user_id, blocked_id),
    CHECK (user_id <> blocked_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX blocks_by_blocked ON blocks (blocked_id, user_id);

-- "Refuse direct messages" of a member (F339).
ALTER TABLE users ADD COLUMN direct_policy TEXT NOT NULL DEFAULT 'everyone'
    CHECK (direct_policy IN ('everyone', 'nobody'));

-- A message was sent once in this direct message: it stays "already open"
-- for a member who refuses direct messages, even once its messages are
-- gone (F339).
ALTER TABLE conversations ADD COLUMN written INTEGER NOT NULL DEFAULT 0
    CHECK (written IN (0, 1));

-- Section `[direct_messages]` of the file: direct messages and groups
-- enabled (F340, F367). Disabling erases nothing.
ALTER TABLE settings ADD COLUMN direct_messages TEXT NOT NULL DEFAULT 'enabled'
    CHECK (direct_messages IN ('enabled', 'disabled'));
ALTER TABLE settings ADD COLUMN direct_groups TEXT NOT NULL DEFAULT 'enabled'
    CHECK (direct_groups IN ('enabled', 'disabled'));
