-- Migration 0019 (V1.8): retention of the direct messages, one duration for
-- every conversation of the server, `keep` of section `[direct_messages]`
-- (F367, F368). No index: the retention pass picks the conversations by
-- `channel_id IN (…)` and reads their old messages through
-- `messages_by_channel_date` (measure (c) of T117; checked by a test of
-- `storage::sqlite::storage`).
ALTER TABLE settings ADD COLUMN direct_keep TEXT NOT NULL DEFAULT 'forever'
    CHECK (direct_keep IN ('forever', 'days_7', 'days_30', 'days_90', 'days_365'));
