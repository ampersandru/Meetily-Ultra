-- Separate server identity store: desktop person IDs are not authentication IDs.
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    disabled INTEGER NOT NULL DEFAULT 0 CHECK (disabled IN (0, 1))
);
CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_user ON sessions(user_id);
CREATE INDEX IF NOT EXISTS sessions_expiry ON sessions(expires_at);

CREATE TABLE IF NOT EXISTS library_groups (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL REFERENCES users(id),
    name TEXT NOT NULL,
    UNIQUE(owner_id, name)
);
CREATE TABLE IF NOT EXISTS library_meetings (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL REFERENCES users(id),
    recording_id TEXT NOT NULL,
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,
    duration REAL NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    group_id TEXT REFERENCES library_groups(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'uploading',
    content TEXT NOT NULL,
    manifest_hash TEXT NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    UNIQUE(owner_id, recording_id)
);
CREATE INDEX IF NOT EXISTS library_owner ON library_meetings(owner_id, id);
CREATE TABLE IF NOT EXISTS library_assets (
    id TEXT PRIMARY KEY,
    meeting_id TEXT REFERENCES library_meetings(id) ON DELETE CASCADE,
    group_id TEXT REFERENCES library_groups(id) ON DELETE CASCADE,
    asset_key TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    size INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    offset INTEGER NOT NULL DEFAULT 0,
    complete INTEGER NOT NULL DEFAULT 0,
    audio_time REAL,
    UNIQUE(meeting_id, asset_key),
    UNIQUE(group_id,asset_key),
    CHECK ((meeting_id IS NOT NULL) != (group_id IS NOT NULL))
);
CREATE TABLE IF NOT EXISTS model_providers (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    config TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS model_defaults (
    kind TEXT PRIMARY KEY,
    provider_id TEXT NOT NULL REFERENCES model_providers(id)
);
CREATE TABLE IF NOT EXISTS processing_jobs (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL REFERENCES users(id),
    meeting_id TEXT NOT NULL REFERENCES library_meetings(id),
    kind TEXT NOT NULL,
    provider TEXT NOT NULL,
    revision INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued',
    error TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS jobs_queue ON processing_jobs(state,created_at);
CREATE TABLE IF NOT EXISTS meeting_revisions (
    id TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL REFERENCES library_meetings(id),
    revision INTEGER NOT NULL,
    content TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE(meeting_id,revision)
);
CREATE TABLE IF NOT EXISTS meeting_vectors (
    meeting_id TEXT PRIMARY KEY REFERENCES library_meetings(id),
    model_identity TEXT NOT NULL,
    vector TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS library_group_details (
    group_id TEXT PRIMARY KEY REFERENCES library_groups(id) ON DELETE CASCADE,
    metadata TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS workspace_documents (
 owner_id TEXT NOT NULL REFERENCES users(id), kind TEXT NOT NULL, id TEXT NOT NULL,
 payload TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1,
 PRIMARY KEY(owner_id,kind,id)
);
CREATE TABLE IF NOT EXISTS attachment_indexes (
 asset_id TEXT PRIMARY KEY REFERENCES library_assets(id) ON DELETE CASCADE,
 owner_id TEXT NOT NULL REFERENCES users(id), text TEXT NOT NULL,
 enabled INTEGER NOT NULL DEFAULT 0, indexed_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS integration_tokens (
 token_hash TEXT PRIMARY KEY REFERENCES sessions(token_hash) ON DELETE CASCADE,
 owner_id TEXT NOT NULL REFERENCES users(id), label TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS attachment_jobs (
 id TEXT PRIMARY KEY,owner_id TEXT NOT NULL REFERENCES users(id),
 asset_id TEXT NOT NULL REFERENCES library_assets(id) ON DELETE CASCADE,
 state TEXT NOT NULL DEFAULT 'queued',error TEXT,created_at INTEGER NOT NULL,
 stage TEXT NOT NULL DEFAULT 'queued',progress INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS attachment_job_active ON attachment_jobs(asset_id) WHERE state IN('queued','running','cancel_requested');
CREATE TABLE IF NOT EXISTS attachment_passages (
 asset_id TEXT PRIMARY KEY REFERENCES library_assets(id) ON DELETE CASCADE,
 passages TEXT NOT NULL, embedding TEXT
);
CREATE TABLE IF NOT EXISTS server_options (id TEXT PRIMARY KEY,payload TEXT NOT NULL);

CREATE TABLE IF NOT EXISTS user_storage_policy (
 owner_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
 quota_bytes INTEGER NOT NULL CHECK (quota_bytes >= 0 AND quota_bytes <= 109951162777600)
);

-- Account deletion revokes access but retains library ownership for recovery.
CREATE TABLE IF NOT EXISTS deleted_users (
    user_id TEXT PRIMARY KEY REFERENCES users(id),
    deleted_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS ready_meeting_search ON library_meetings(owner_id,created_at DESC,id)
    WHERE deleted=0 AND status='ready';
CREATE INDEX IF NOT EXISTS processing_owner_queue ON processing_jobs(owner_id,state,created_at,id);
