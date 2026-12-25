-- Migration 0024 (V1.12): limits of the videos (F470, F472, F473) and right
-- to send a webcam (F469).

-- `share_max_definition`, `share_max_frame_rate`, `webcams_per_channel`,
-- `webcam_max_definition` and `webcam_max_bitrate_kbps` of the file, next to
-- `share_max_bitrate_kbps`. One set for the whole server.
ALTER TABLE settings ADD COLUMN share_max_definition TEXT NOT NULL DEFAULT '1440p'
    CHECK (share_max_definition IN ('720p', '1080p', '1440p'));
ALTER TABLE settings ADD COLUMN share_max_frame_rate INTEGER NOT NULL DEFAULT 60
    CHECK (share_max_frame_rate IN (30, 60));
ALTER TABLE settings ADD COLUMN webcams_per_channel INTEGER NOT NULL DEFAULT 8
    CHECK (webcams_per_channel IN (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16));
ALTER TABLE settings ADD COLUMN webcam_max_definition TEXT NOT NULL DEFAULT '1080p'
    CHECK (webcam_max_definition IN ('480p', '720p', '1080p'));
ALTER TABLE settings ADD COLUMN webcam_max_bitrate_kbps INTEGER NOT NULL DEFAULT 3000
    CHECK (webcam_max_bitrate_kbps BETWEEN 500 AND 6000);

-- Who can send their webcam in a voice channel; without effect on a text
-- channel.
ALTER TABLE channels ADD COLUMN webcam TEXT NOT NULL DEFAULT 'everyone'
    CHECK (webcam IN ('everyone', 'admins', 'nobody'));
