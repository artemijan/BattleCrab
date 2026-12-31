//! `m20261220_000001_fort_seed`: every fortress with its people, and a second
//! run that leaves an owner alone.

use commons::number::ToNumber;
use sea_orm_migration::MigratorTrait;
use sea_orm_migration::sea_orm::SqlxSqliteConnector;
use sqlx::sqlite::SqlitePoolOptions;

#[tokio::test]
async fn the_fortresses_are_seeded_once() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let db = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool.clone());
    let before = migration::Migrator::migrations()
        .iter()
        .position(|m| m.name() == "m20261220_000001_fort_seed")
        .unwrap()
        .to_u32();
    migration::Migrator::up(&db, Some(before)).await.unwrap();
    sqlx::query("INSERT INTO fort (id, name, owner) VALUES (101, 'Shanty', 77)")
        .execute(&pool)
        .await
        .unwrap();
    migration::Migrator::up(&db, None).await.unwrap();

    let count = async |sql: &'static str| -> i64 {
        sqlx::query_scalar(sql).fetch_one(&pool).await.unwrap()
    };
    assert_eq!(count("SELECT COUNT(*) FROM fort").await, 20);
    assert_eq!(count("SELECT owner FROM fort WHERE id = 101").await, 77);
    assert_eq!(count("SELECT COUNT(*) FROM fort_spawnlist").await, 350);
    assert_eq!(count("SELECT COUNT(*) FROM fort_siege_guards").await, 3497);
}
