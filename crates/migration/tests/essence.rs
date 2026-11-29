//! `m20261101_000001_essence` against a database that already holds Salvation
//! rows: existing rows get the new columns' defaults, a boss still in
//! Salvation's lair moves to Essence's, a boss elsewhere stays put, and only
//! Essence's residences remain.

use sea_orm_migration::MigratorTrait;
use sea_orm_migration::sea_orm::SqlxSqliteConnector;
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};

async fn ints(pool: &SqlitePool, sql: &str) -> Vec<i64> {
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get(0))
        .collect()
}

#[tokio::test]
async fn a_salvation_database_keeps_its_rows() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let db = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool.clone());
    let essence = migration::Migrator::migrations()
        .iter()
        .position(|m| m.name() == "m20261101_000001_essence")
        .unwrap() as u32;
    migration::Migrator::up(&db, Some(essence)).await.unwrap();

    for sql in [
        "INSERT INTO characters (charId, char_name) VALUES (1, 'Kain')",
        // Orfen alive away from Salvation's seed spot.
        "UPDATE grandboss_data SET loc_x = 1, loc_y = 2, loc_z = 3 WHERE boss_id = 29014",
        "INSERT INTO castle (id, name) VALUES (1, 'Gludio'), (3, 'Giran')",
        "UPDATE castle SET treasury = 500 WHERE id = 3",
        "INSERT INTO fort (id, name) VALUES (101, 'Shanty')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }

    migration::Migrator::up(&db, Some(1)).await.unwrap();

    assert_eq!(
        ints(
            &pool,
            "SELECT deaths FROM characters UNION ALL SELECT kills FROM characters"
        )
        .await,
        [0, 0]
    );
    assert_eq!(
        ints(
            &pool,
            "SELECT loc_x FROM grandboss_data WHERE boss_id IN (29001, 29014) ORDER BY boss_id"
        )
        .await,
        [93069, 1],
        "Queen Ant moves out of Salvation's lair; a live Orfen stays where it is"
    );
    assert_eq!(
        ints(
            &pool,
            "SELECT COUNT(*) FROM grandboss_data WHERE boss_id = 29022"
        )
        .await,
        [1],
        "Zaken is seeded"
    );
    assert_eq!(
        ints(&pool, "SELECT id FROM castle ORDER BY id").await,
        [3, 7]
    );
    assert_eq!(
        ints(&pool, "SELECT treasury FROM castle WHERE id = 3").await,
        [500],
        "a castle Essence keeps keeps its row"
    );
    assert_eq!(ints(&pool, "SELECT id FROM fort").await, [122]);
    assert_eq!(
        ints(
            &pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'underground_coliseum'"
        )
        .await,
        [0]
    );
}
