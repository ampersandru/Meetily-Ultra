CREATE TABLE attachments (
 id TEXT PRIMARY KEY NOT NULL,
 meeting_id TEXT REFERENCES meetings(id) ON DELETE CASCADE,
 group_id TEXT REFERENCES groups(id) ON DELETE CASCADE,
 filename TEXT NOT NULL, extension TEXT NOT NULL, kind TEXT NOT NULL,
 size_bytes INTEGER NOT NULL, ai_enabled INTEGER NOT NULL DEFAULT 1,
 status TEXT NOT NULL DEFAULT 'not_indexed', error TEXT,
 indexed_model TEXT, created_at TEXT NOT NULL DEFAULT (datetime('now')),
 CHECK ((meeting_id IS NOT NULL) != (group_id IS NOT NULL))
);
CREATE INDEX attachments_meeting ON attachments(meeting_id);
CREATE INDEX attachments_group ON attachments(group_id);
CREATE TABLE attachment_chunks (
 id TEXT PRIMARY KEY NOT NULL, attachment_id TEXT NOT NULL REFERENCES attachments(id) ON DELETE CASCADE,
 location TEXT NOT NULL, content TEXT NOT NULL, time REAL,
 model_id TEXT, vector BLOB, preview TEXT
);
CREATE INDEX attachment_chunks_owner ON attachment_chunks(attachment_id);
CREATE TABLE attachment_settings (id INTEGER PRIMARY KEY CHECK(id=1), enabled INTEGER NOT NULL DEFAULT 0);
INSERT INTO attachment_settings VALUES(1,0);
