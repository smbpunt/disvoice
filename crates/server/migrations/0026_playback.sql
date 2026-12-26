-- Migration 0026 (V1.14): music and videos of the voice channels (F541, F542,
-- F545) and the notes they leave in the chat (F539, F540).

-- Who can launch music or a video in a voice channel; without effect on a
-- text channel.
ALTER TABLE channels ADD COLUMN playback TEXT NOT NULL DEFAULT 'everyone'
    CHECK (playback IN ('everyone', 'admins', 'nobody'));

-- `enabled` of `[playback]`: can music and videos be launched? Disabling
-- erases nothing.
ALTER TABLE settings ADD COLUMN playback_enabled TEXT NOT NULL DEFAULT 'enabled'
    CHECK (playback_enabled IN ('enabled', 'disabled'));

-- `companion_key` of `[playback]`: Ed25519 public key of the only music
-- program let in (checked by the server before writing). NULL: none.
ALTER TABLE settings ADD COLUMN companion_key BLOB
    CHECK (companion_key IS NULL
           OR (typeof(companion_key) = 'blob' AND length(companion_key) = 32));

-- The note of a message left by a music or a video: `messages` keeps the
-- member who asked for it as its author, and an empty body. The note leaves
-- with its message, whatever deletes it (author, admin, retention, quota,
-- deletion of the channel). Its title is searched like a body: its words go
-- to `message_words` under the identifier of the message.
CREATE TABLE playback_notes (
    message_id  INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
    media       TEXT NOT NULL CHECK (media IN ('music', 'video')),
    video_id    TEXT NOT NULL CHECK (length(video_id) = 11
                                     AND video_id NOT GLOB '*[^A-Za-z0-9_-]*'),
    title       TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 150),
    outcome     TEXT NOT NULL CHECK (outcome IN ('played', 'blocked', 'live', 'failed'))
) STRICT;
