-- Migration 0030 (V1.16): « Who can? » and the inherited settings of the
-- channels (F604, F611). Each setting has a value for the whole server, in
-- `settings` and in the lists without category nor channel; a category or a
-- channel may have its own, otherwise it follows what is above. Nothing of the
-- old settings is converted: every channel follows the server (X193).
--
-- `channels` is never rebuilt: the messages are deleted with their channel, and
-- dropping the table would delete them all. `bitrate_kbps` stays, without use:
-- the rule of the table ties it to the type of the channel.
ALTER TABLE channels DROP COLUMN history;
ALTER TABLE channels DROP COLUMN audience;
ALTER TABLE channels DROP COLUMN share;
ALTER TABLE channels DROP COLUMN formatting;
ALTER TABLE channels DROP COLUMN files;
ALTER TABLE channels DROP COLUMN keep_files;
ALTER TABLE channels DROP COLUMN keep_messages;
ALTER TABLE channels DROP COLUMN webcam;
ALTER TABLE channels DROP COLUMN playback;

-- NULL: the value of the category, or of the server.
ALTER TABLE channels ADD COLUMN history TEXT
    CHECK (history IN ('full', 'since_join'));
ALTER TABLE channels ADD COLUMN formatting TEXT
    CHECK (formatting IN ('enabled', 'disabled'));
ALTER TABLE channels ADD COLUMN keep_files TEXT
    CHECK (keep_files IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
ALTER TABLE channels ADD COLUMN keep_messages TEXT
    CHECK (keep_messages IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
ALTER TABLE channels ADD COLUMN own_bitrate_kbps INTEGER;

-- NULL: the value of the server.
ALTER TABLE categories ADD COLUMN history TEXT
    CHECK (history IN ('full', 'since_join'));
ALTER TABLE categories ADD COLUMN formatting TEXT
    CHECK (formatting IN ('enabled', 'disabled'));
ALTER TABLE categories ADD COLUMN keep_files TEXT
    CHECK (keep_files IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
ALTER TABLE categories ADD COLUMN keep_messages TEXT
    CHECK (keep_messages IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
ALTER TABLE categories ADD COLUMN own_bitrate_kbps INTEGER;

-- Values of the server; `default_bitrate_kbps` already holds the bitrate.
ALTER TABLE settings ADD COLUMN default_history TEXT NOT NULL DEFAULT 'since_join'
    CHECK (default_history IN ('full', 'since_join'));
ALTER TABLE settings ADD COLUMN default_formatting TEXT NOT NULL DEFAULT 'enabled'
    CHECK (default_formatting IN ('enabled', 'disabled'));
ALTER TABLE settings ADD COLUMN default_keep_files TEXT NOT NULL DEFAULT 'forever'
    CHECK (default_keep_files IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
ALTER TABLE settings ADD COLUMN default_keep_messages TEXT NOT NULL DEFAULT 'forever'
    CHECK (default_keep_messages IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));

-- Roles that may do an action: for a category, for a channel, or for the whole
-- server without either. A list may be empty, for the admins alone: that is not
-- the same as having none, which follows what is above.
CREATE TABLE permission_lists (
    id          INTEGER PRIMARY KEY,
    category_id INTEGER REFERENCES categories(id) ON DELETE CASCADE,
    channel_id  INTEGER REFERENCES channels(id) ON DELETE CASCADE,
    action      TEXT NOT NULL CHECK (action IN ('view', 'write', 'react', 'send_files',
                    'mention_everyone', 'speak', 'share', 'webcam', 'launch', 'control')),
    CHECK (category_id IS NULL OR channel_id IS NULL)
) STRICT;

CREATE UNIQUE INDEX permission_lists_by_scope ON permission_lists
    (COALESCE(category_id, 0), COALESCE(channel_id, 0), action);
CREATE INDEX permission_lists_by_category ON permission_lists (category_id);
CREATE INDEX permission_lists_by_channel ON permission_lists (channel_id);

-- A deleted role leaves the lists, which stay, even empty (X196).
CREATE TABLE permission_list_roles (
    list_id     INTEGER NOT NULL REFERENCES permission_lists(id) ON DELETE CASCADE,
    role_id     INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    PRIMARY KEY (list_id, role_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX permission_list_roles_by_role ON permission_list_roles (role_id);

INSERT INTO permission_lists (action) VALUES
    ('view'), ('write'), ('react'), ('send_files'), ('mention_everyone'),
    ('speak'), ('share'), ('webcam'), ('launch'), ('control');

-- All open to the members but these two, for the admins (F604).
INSERT INTO permission_list_roles (list_id, role_id)
    SELECT l.id, r.id FROM permission_lists l JOIN roles r ON r.id = 4
    WHERE l.action NOT IN ('mention_everyone', 'control');
