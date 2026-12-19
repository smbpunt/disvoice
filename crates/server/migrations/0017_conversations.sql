-- Migration 0017 (V1.8): conversations (F315 to F330), schema measured by
-- T117 (docs/v1.8/decisions.md).

-- A conversation is a place of chat: it has its row in `channels`, so that
-- the chat tables keep their foreign keys. The layout only reads the rows
-- whose place is `layout`; a conversation row has no category, an empty
-- name, kind `text` and position 0. Its kind is written twice
-- (`channels.place`, `conversations.kind`), by the same function and in the
-- same transaction.
ALTER TABLE channels ADD COLUMN place TEXT NOT NULL DEFAULT 'layout'
    CHECK (place IN ('layout', 'direct', 'group'));

-- A direct message keeps its pair in order (`low_user_id < high_user_id`):
-- one per pair of members. `last_activity` is `created_at` at creation, then
-- the instant of each new message; it never moves back.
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

-- Participants: arrival, floor of reading (nothing at or under it is
-- readable), hidden from their list, last reading published (F328).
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

-- The layout, and the unread of the channels, read only the layout.
CREATE INDEX channels_in_layout ON channels (category_id, position) WHERE place = 'layout';
