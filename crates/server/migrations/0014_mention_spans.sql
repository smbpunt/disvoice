-- Migration 0014 (V1.7): place of each `@nickname` of a message (F281,
-- F282). A span keeps the identity it designates, never the nickname: the
-- current nickname is joined at each reading. `rank` orders the spans of a
-- message by increasing `start`. The mentions (`message_mentions`) do not
-- change. The spans of the existing messages are computed by the Rust step
-- of the migration, for the mentions already kept only.
CREATE TABLE mention_spans (
    message_id  INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    rank        INTEGER NOT NULL CHECK (rank BETWEEN 0 AND 99),
    start       INTEGER NOT NULL CHECK (start BETWEEN 0 AND 1998),
    length      INTEGER NOT NULL CHECK (length BETWEEN 2 AND 2000),
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (message_id, rank)
) STRICT, WITHOUT ROWID;
