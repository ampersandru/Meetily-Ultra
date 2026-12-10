ALTER TABLE embedding_settings ADD COLUMN auto_index_after_processing INTEGER NOT NULL DEFAULT 0;
UPDATE embedding_settings SET provider = 'local', semantic_search_enabled = 0 WHERE provider = 'disabled';
ALTER TABLE meetings ADD COLUMN search_post_transcribed_at TEXT;
