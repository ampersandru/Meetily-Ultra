//! Idempotent, non-destructive schema migrations for legacy SQLite databases.
use sqlx::{SqlitePool,SqliteConnection};

async fn has_column(db: &mut SqliteConnection, table: &str, column: &str) -> Result<bool, sqlx::Error> {
    let query = format!("SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?)");
    sqlx::query_scalar(&query).bind(column).fetch_one(db).await
}

pub async fn run(db: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut tx=db.begin().await?;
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
    tx.commit().await
}
