-- Migration 0015 (V1.7): tagline and links of a profile (F293, F294), and
-- the parts of the profile enabled by the server (F312). A link is a site of
-- the list and a handle, never an address (L3). The status is never stored:
-- it lives in the session only (F287).

-- Tagline of a member; NULL: none.
ALTER TABLE users ADD COLUMN tagline TEXT
    CHECK (tagline IS NULL OR length(tagline) BETWEEN 1 AND 100);

-- Links of a member, 0 to 5, in the order they chose (`rank`).
CREATE TABLE profile_links (
    user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    rank     INTEGER NOT NULL CHECK (rank BETWEEN 0 AND 4),
    site     TEXT NOT NULL CHECK (site IN ('github', 'gitlab', 'twitch', 'youtube', 'x',
                                           'bluesky', 'instagram', 'tiktok', 'steam',
                                           'reddit', 'linkedin')),
    handle   TEXT NOT NULL CHECK (length(handle) BETWEEN 1 AND 64),
    PRIMARY KEY (user_id, rank)
) STRICT, WITHOUT ROWID;

-- Parts of the profile enabled, section `[profile]` of the file (F312).
ALTER TABLE settings ADD COLUMN profile_photos TEXT NOT NULL DEFAULT 'enabled'
    CHECK (profile_photos IN ('enabled', 'disabled'));
ALTER TABLE settings ADD COLUMN profile_links TEXT NOT NULL DEFAULT 'enabled'
    CHECK (profile_links IN ('enabled', 'disabled'));
ALTER TABLE settings ADD COLUMN profile_taglines TEXT NOT NULL DEFAULT 'enabled'
    CHECK (profile_taglines IN ('enabled', 'disabled'));
