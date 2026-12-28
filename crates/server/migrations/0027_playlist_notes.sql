-- Migration 0027 (V1.14, protocol 15): the note of a message is that of an
-- entry, or that of a playlist launched at once (F563). An entry that plays is
-- `launched`, no longer `played` (F539).
CREATE TABLE playback_notes_new (
    message_id  INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
    media       TEXT NOT NULL CHECK (media IN ('music', 'video')),
    -- Entry: its video and what became of it. NULL for a playlist.
    video_id    TEXT CHECK (length(video_id) = 11
                            AND video_id NOT GLOB '*[^A-Za-z0-9_-]*'),
    outcome     TEXT CHECK (outcome IN ('launched', 'blocked', 'live', 'failed')),
    -- Playlist: which one, and how many of its entries were added. NULL for an
    -- entry.
    playlist_id TEXT CHECK (length(playlist_id) BETWEEN 1 AND 64
                            AND playlist_id NOT GLOB '*[^A-Za-z0-9_-]*'),
    added       INTEGER CHECK (added BETWEEN 1 AND 200),
    -- NULL: name of a playlist not known.
    title       TEXT CHECK (length(title) BETWEEN 1 AND 150),
    CHECK ((video_id IS NOT NULL AND outcome IS NOT NULL AND title IS NOT NULL
            AND playlist_id IS NULL AND added IS NULL)
           OR (playlist_id IS NOT NULL AND added IS NOT NULL
               AND video_id IS NULL AND outcome IS NULL))
) STRICT;

INSERT INTO playback_notes_new (message_id, media, video_id, outcome, title)
    SELECT message_id, media, video_id,
           CASE outcome WHEN 'played' THEN 'launched' ELSE outcome END, title
    FROM playback_notes;

DROP TABLE playback_notes;

ALTER TABLE playback_notes_new RENAME TO playback_notes;
