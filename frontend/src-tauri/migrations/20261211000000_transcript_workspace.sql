CREATE TABLE transcript_editor_state (
 meeting_id TEXT PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
 revision INTEGER NOT NULL DEFAULT 0, text_revision INTEGER NOT NULL DEFAULT 0, original TEXT NOT NULL, cursor INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE transcript_edit_history (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
 before_json TEXT NOT NULL, after_json TEXT NOT NULL
);
CREATE INDEX transcript_edit_history_meeting ON transcript_edit_history(meeting_id,id);
CREATE TABLE transcript_annotations (
 id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
 transcript_id TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('bookmark','highlight')),
 quote TEXT NOT NULL DEFAULT '', label TEXT NOT NULL DEFAULT '', color TEXT NOT NULL DEFAULT 'yellow'
);
CREATE INDEX transcript_annotations_meeting ON transcript_annotations(meeting_id);
CREATE TABLE file_import_queue (
 id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL, title TEXT NOT NULL,
 options TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'queued', meeting_id TEXT, error TEXT
);
