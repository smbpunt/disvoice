-- Migration 0028 (V1.15): last time a member was connected without being
-- invisible (F586); NULL: not known. The former date was that of every login,
-- even an invisible one: it is forgotten for the members already there.
ALTER TABLE users DROP COLUMN last_seen_at;
ALTER TABLE users ADD COLUMN last_seen_at INTEGER;
