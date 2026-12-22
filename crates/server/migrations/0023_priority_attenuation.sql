-- Migration 0023 (V1.10): attenuation of the priority speaker (F437).

-- `priority_attenuation_percent` of the file: how much the listeners lower
-- the other voices, in percent. One value for the whole server.
ALTER TABLE settings ADD COLUMN priority_attenuation_percent INTEGER NOT NULL DEFAULT 70
    CHECK (priority_attenuation_percent IN (0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100));
