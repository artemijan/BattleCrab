use commons::db::testing::TestDb;
use sea_orm_migration::prelude::MigratorTrait;
use sea_orm_migration::sea_orm::{ConnectionTrait, Database, DatabaseConnection};

use crate::Migrator;

pub async fn migrated_db(tag: &str) -> TestDb {
    let test_db = TestDb::new(tag).await;
    let db = commons::db::connect(&test_db.url, 1).await.unwrap();
    if !test_db.is_postgres() {
        // `synchronous = OFF`: tests running in parallel otherwise wait on each
        // other's disk writes, and a crash may lose a scratch file.
        db.execute_unprepared("PRAGMA synchronous = OFF")
            .await
            .unwrap();
    }
    Migrator::up(&db, None).await.unwrap();
    db.close().await.unwrap();
    test_db
}

/// For a test that needs only one connection: a second one would open its own
/// empty database.
pub async fn migrated_in_memory() -> DatabaseConnection {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    Migrator::up(&db, None).await.unwrap();
    db
}
