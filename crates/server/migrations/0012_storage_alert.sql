-- Migration 0012 (V1.6): threshold of the storage alert, set by the admins
-- (F267): 80 % by default, existing servers included; 1 to 100 %.
ALTER TABLE settings ADD COLUMN storage_alert_percent INTEGER NOT NULL DEFAULT 80
    CHECK (storage_alert_percent BETWEEN 1 AND 100);
