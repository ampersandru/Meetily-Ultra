//! Idempotent, non-destructive schema migrations for legacy SQLite databases.
use sqlx::{SqlitePool,SqliteConnection};

async fn has_column(db: &mut SqliteConnection, table: &str, column: &str) -> Result<bool, sqlx::Error> {
    let query = format!("SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?)");
    sqlx::query_scalar(&query).bind(column).fetch_one(db).await
}

pub async fn run(db: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    if !has_column(&mut tx, "library_meetings", "group_id").await? {
        sqlx::query(
            "ALTER TABLE library_meetings ADD COLUMN group_id TEXT REFERENCES library_groups(id) ON DELETE SET NULL",
        )
        .execute(&mut *tx)
        .await?;
    }
    if !has_column(&mut tx, "library_meetings", "status").await? {
        sqlx::query("ALTER TABLE library_meetings ADD COLUMN status TEXT NOT NULL DEFAULT 'ready'")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "library_meetings", "deleted").await? {
        sqlx::query("ALTER TABLE library_meetings ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "library_meetings", "revision").await? {
        sqlx::query("ALTER TABLE library_meetings ADD COLUMN revision INTEGER NOT NULL DEFAULT 1")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "library_assets", "group_id").await? {
        sqlx::query(
            "ALTER TABLE library_assets ADD COLUMN group_id TEXT REFERENCES library_groups(id) ON DELETE CASCADE",
        )
        .execute(&mut *tx)
        .await?;
    }
    if !has_column(&mut tx, "library_assets", "audio_time").await? {
        sqlx::query("ALTER TABLE library_assets ADD COLUMN audio_time REAL")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "library_assets", "offset").await? {
        sqlx::query("ALTER TABLE library_assets ADD COLUMN offset INTEGER NOT NULL DEFAULT 0")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "library_assets", "complete").await? {
        sqlx::query("ALTER TABLE library_assets ADD COLUMN complete INTEGER NOT NULL DEFAULT 0")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "attachment_passages", "embedding").await? {
        sqlx::query("ALTER TABLE attachment_passages ADD COLUMN embedding TEXT")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "attachment_indexes", "enabled").await? {
        sqlx::query("ALTER TABLE attachment_indexes ADD COLUMN enabled INTEGER NOT NULL DEFAULT 0")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "attachment_indexes", "indexed_at").await? {
        sqlx::query(
            "ALTER TABLE attachment_indexes ADD COLUMN indexed_at INTEGER NOT NULL DEFAULT 0",
        )
        .execute(&mut *tx)
        .await?;
    }
    if !has_column(&mut tx, "attachment_jobs", "stage").await? {
        sqlx::query("ALTER TABLE attachment_jobs ADD COLUMN stage TEXT NOT NULL DEFAULT 'queued'")
            .execute(&mut *tx)
            .await?;
    }
    if !has_column(&mut tx, "attachment_jobs", "progress").await? {
        sqlx::query("ALTER TABLE attachment_jobs ADD COLUMN progress INTEGER")
            .execute(&mut *tx)
            .await?;
    }
    // Cover ORDER BY with metadata-only indexes so large TEXT/JSON never needs
    // a sorter payload merely to choose the next bounded retrieval page.
    sqlx::query("CREATE INDEX IF NOT EXISTS library_owner_created ON library_meetings(owner_id,created_at DESC,id)").execute(&mut *tx).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS attachment_owner_created ON attachment_indexes(owner_id,enabled,indexed_at DESC,asset_id)").execute(&mut *tx).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS batch_steps(ordinal INTEGER PRIMARY KEY AUTOINCREMENT,owner_id TEXT NOT NULL,target TEXT NOT NULL,kind TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'queued',job_id TEXT,error TEXT)").execute(&mut *tx).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS batch_owner_state ON batch_steps(owner_id,state,ordinal)").execute(&mut *tx).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS activity_dismissals(owner_id TEXT NOT NULL,job_id TEXT NOT NULL,PRIMARY KEY(owner_id,job_id))").execute(&mut *tx).await?;
    tx.commit().await
}
