//! Migrated databases for tests in every crate: the schema production gets
//! from `l2r-migrate up`, never a copy of someone's local `salvation.db`.

use commons::db::testing::TestDb;
use sea_orm_migration::prelude::MigratorTrait;
use sea_orm_migration::sea_orm::{ConnectionTrait, Database, DatabaseConnection};

use crate::Migrator;

/// A scratch database of its own: a SQLite file, or a PostgreSQL database
/// under `L2R_TEST_DATABASE_URL`. It goes when the value is dropped.
pub async fn migrated_db(tag: &str) -> TestDb {
    let test_db = TestDb::new(tag).await;
    let db = commons::db::connect(&test_db.url, 1).await.unwrap();
    if !test_db.is_postgres() {
        // The migrations commit hundreds of times, and each commit waits for
        // the disk. With every core running a test like this they wait for
        // each other, over a second each. A crash may take a scratch file.
        db.execute_unprepared("PRAGMA synchronous = OFF")
            .await
            .unwrap();
    }
    Migrator::up(&db, None).await.unwrap();
    db.close().await.unwrap();
    test_db
}

/// A SQLite database in memory, for a test that needs only one connection: a
/// second one would open its own empty database.
pub async fn migrated_in_memory() -> DatabaseConnection {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    Migrator::up(&db, None).await.unwrap();
    db
}
