//! `accounts.password` for a salted hash (`commons::crypt::hash_password`), 87
//! characters, where Java's SHA-1 took 28. Only PostgreSQL holds a column to its
//! declared length; SQLite stores any, and there a new type would mean
//! rebuilding the table for nothing.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseBackend};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.get_database_backend() != DatabaseBackend::Postgres {
            return Ok(());
        }
        manager
            .get_connection()
            .execute_unprepared("ALTER TABLE accounts ALTER COLUMN password TYPE VARCHAR(255)")
            .await?;
        Ok(())
    }

    /// Keeps the width: the hashes stored since would not fit the old one.
    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Ok(())
    }
}
