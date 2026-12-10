-- Semantic search embeddings (local embeddinggemma2 or remote OpenAI-compatible)
-- and Local AI MCP server configuration.

CREATE TABLE IF NOT EXISTS embedding_settings (
    id TEXT PRIMARY KEY NOT NULL DEFAULT 'default',
    provider TEXT NOT NULL DEFAULT 'disabled',
    local_model_path TEXT NOT NULL DEFAULT '',
    remote_base_url TEXT NOT NULL DEFAULT '',
    remote_api_key TEXT NOT NULL DEFAULT '',
    remote_model TEXT NOT NULL DEFAULT 'embeddinggemma2',
    dimensions INTEGER NOT NULL DEFAULT 0,
    max_context INTEGER NOT NULL DEFAULT 2048,
    image_embeddings_enabled INTEGER NOT NULL DEFAULT 0,
    semantic_search_enabled INTEGER NOT NULL DEFAULT 1,
    default_search_mode TEXT NOT NULL DEFAULT 'hybrid',
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO embedding_settings (id) VALUES ('default');

CREATE TABLE IF NOT EXISTS embedding_chunks (
    id TEXT PRIMARY KEY NOT NULL,
    meeting_id TEXT NOT NULL,
    source_type TEXT NOT NULL,
    speaker_label TEXT,
    chunk_index INTEGER NOT NULL,
    start_ms INTEGER,
    end_ms INTEGER,
    content TEXT NOT NULL,
    model_id TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    vector BLOB NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_embedding_chunks_meeting ON embedding_chunks(meeting_id);
CREATE INDEX IF NOT EXISTS idx_embedding_chunks_model ON embedding_chunks(model_id);

CREATE TABLE IF NOT EXISTS mcp_settings (
    id TEXT PRIMARY KEY NOT NULL DEFAULT 'default',
    enabled INTEGER NOT NULL DEFAULT 0,
    read_only INTEGER NOT NULL DEFAULT 1,
    allow_lan INTEGER NOT NULL DEFAULT 0,
    require_auth INTEGER NOT NULL DEFAULT 1,
    bearer_token TEXT NOT NULL DEFAULT '',
    port INTEGER NOT NULL DEFAULT 8790,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO mcp_settings (id) VALUES ('default');
