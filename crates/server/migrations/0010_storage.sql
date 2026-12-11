-- Migration 0010 (V1.6): retention of the channels, storage limits of the
-- server (F255 to F260).

-- How long a channel keeps its files and its messages (F258): "forever" by
-- default, existing channels included.
ALTER TABLE channels ADD COLUMN keep_files TEXT NOT NULL DEFAULT 'forever'
    CHECK (keep_files IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
ALTER TABLE channels ADD COLUMN keep_messages TEXT NOT NULL DEFAULT 'forever'
    CHECK (keep_messages IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));

-- Maximum size of a file (10 MiB by default, 1 MiB to 1 GiB) and quotas
-- (F259): none by default, never 0.
ALTER TABLE settings ADD COLUMN max_file_bytes INTEGER NOT NULL DEFAULT 10485760
    CHECK (max_file_bytes BETWEEN 1048576 AND 1073741824);
ALTER TABLE settings ADD COLUMN total_quota_bytes INTEGER CHECK (total_quota_bytes > 0);
ALTER TABLE settings ADD COLUMN member_quota_bytes INTEGER CHECK (member_quota_bytes > 0);

-- The retention reads the oldest messages of a channel by date.
CREATE INDEX messages_by_channel_date ON messages (channel_id, created_at);
