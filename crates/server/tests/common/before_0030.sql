-- Takes a database back before migration 0030, without its settings: the
-- downgrades of the older migrations start from there.
DROP TABLE channel_access;
ALTER TABLE users ADD COLUMN history_floor INTEGER NOT NULL DEFAULT 0;
ALTER TABLE bans DROP COLUMN ended;
DROP TABLE permission_list_roles;
DROP TABLE permission_lists;
ALTER TABLE settings DROP COLUMN default_keep_messages;
ALTER TABLE settings DROP COLUMN default_keep_files;
ALTER TABLE settings DROP COLUMN default_formatting;
ALTER TABLE settings DROP COLUMN default_history;
ALTER TABLE categories DROP COLUMN own_bitrate_kbps;
ALTER TABLE categories DROP COLUMN keep_messages;
ALTER TABLE categories DROP COLUMN keep_files;
ALTER TABLE categories DROP COLUMN formatting;
ALTER TABLE categories DROP COLUMN history;
ALTER TABLE channels DROP COLUMN own_bitrate_kbps;
ALTER TABLE channels DROP COLUMN keep_messages;
ALTER TABLE channels DROP COLUMN keep_files;
ALTER TABLE channels DROP COLUMN formatting;
ALTER TABLE channels DROP COLUMN history;
ALTER TABLE channels ADD COLUMN history TEXT NOT NULL DEFAULT 'since_join';
ALTER TABLE channels ADD COLUMN audience TEXT NOT NULL DEFAULT 'everyone';
ALTER TABLE channels ADD COLUMN share TEXT NOT NULL DEFAULT 'everyone';
ALTER TABLE channels ADD COLUMN formatting TEXT NOT NULL DEFAULT 'enabled';
ALTER TABLE channels ADD COLUMN files TEXT NOT NULL DEFAULT 'everyone';
ALTER TABLE channels ADD COLUMN keep_files TEXT NOT NULL DEFAULT 'forever';
ALTER TABLE channels ADD COLUMN keep_messages TEXT NOT NULL DEFAULT 'forever';
