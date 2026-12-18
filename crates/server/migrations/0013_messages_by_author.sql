-- Migration 0013 (V1.7): messages of an author, counted on demand by the
-- profile of a member (F307) without going through the whole table.
CREATE INDEX messages_by_author ON messages (author_id);
