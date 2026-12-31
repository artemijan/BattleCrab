//! `m20261224_000001_stale_class_buffs`: buff rows of an inactive class index
//! go; the active index's buffs and every reuse row stay.

use commons::number::ToNumber;
use sea_orm_migration::MigratorTrait;
use sea_orm_migration::sea_orm::SqlxSqliteConnector;
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};

async fn rows(pool: &SqlitePool) -> Vec<(i64, i64, i64, i64)> {
    sqlx::query(
        "SELECT charId, skill_id, class_index, restore_type FROM character_skills_save \
         ORDER BY charId, skill_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get("charId"),
            r.get("skill_id"),
            r.get("class_index"),
            r.get("restore_type"),
        )
    })
    .collect()
}

#[tokio::test]
async fn only_inactive_class_buff_rows_are_dropped() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let db = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool.clone());
    let cleanup = migration::Migrator::migrations()
        .iter()
        .position(|m| m.name() == "m20261224_000001_stale_class_buffs")
        .unwrap()
        .to_u32();
    migration::Migrator::up(&db, Some(cleanup)).await.unwrap();

    // 1 is on its base class (index 0); 2 is on its subclass 98 at index 1.
    sqlx::query(
        "INSERT INTO characters (charId, char_name, classid, base_class) \
         VALUES (1, 'a', 10, 10), (2, 'b', 98, 10)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO character_subclasses (charId, class_id, class_index) VALUES (2, 98, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO character_skills_save (charId, skill_id, skill_level, class_index, restore_type) \
         VALUES (1, 100, 1, 0, 0), (1, 101, 1, 1, 0), (1, 102, 1, 1, 1), \
                (2, 200, 1, 0, 0), (2, 201, 1, 1, 0), (2, 202, 1, 0, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    migration::Migrator::up(&db, None).await.unwrap();
    assert_eq!(
        rows(&pool).await,
        [
            (1, 100, 0, 0),
            (1, 102, 1, 1),
            (2, 201, 1, 0),
            (2, 202, 0, 1),
        ]
    );
}
