-- Migration 0013 (V1.7): messages of an author, counted on demand by the
-- profile of a member (F307) without going through the whole table. The
-- index covers `channel_id` too: the count keeps the channels of the layout
-- only (F330) without reading a single row of `messages`.
CREATE INDEX messages_by_author ON messages (author_id, channel_id);
