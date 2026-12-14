CREATE TABLE IF NOT EXISTS visual_index_settings (id TEXT PRIMARY KEY, config TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS indexed_video_frames (
 id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
 relative_path TEXT NOT NULL, start_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS video_frame_meeting ON indexed_video_frames(meeting_id);

CREATE TABLE IF NOT EXISTS meeting_visual_overrides (meeting_id TEXT PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE, video_enabled INTEGER NOT NULL DEFAULT 0);

CREATE TABLE IF NOT EXISTS visual_index_receipts (meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE, model_id TEXT NOT NULL, fingerprint TEXT NOT NULL, PRIMARY KEY(meeting_id,model_id));
