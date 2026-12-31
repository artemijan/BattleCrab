use sea_orm_migration::prelude::*;

use crate::dialect::{dflt, master_email_index, ty};
use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseBackend};

#[derive(DeriveMigrationName)]
pub struct Migration;

const CARRIED: &[&str] = &[
    "login",
    "password",
    "email",
    "created_time",
    "lastactive",
    "accessLevel",
    "lastIP",
    "lastServer",
    "pcIp",
    "hop1",
    "hop2",
    "hop3",
    "hop4",
];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.has_column("accounts", "is_verified").await? {
            manager
                .get_connection()
                .execute_unprepared(master_email_index(manager))
                .await?;
            return Ok(());
        }

        manager
            .create_table(
                Table::create()
                    .table(Alias::new("accounts_new"))
                    .col(
                        // A NULL login marks a master account.
                        ColumnDef::new(Alias::new("login"))
                            .custom(ty(manager, "VARCHAR(45)"))
                            .null()
                            .default(dflt(manager, "NULL"))
                            .unique_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("password"))
                            .custom(ty(manager, "VARCHAR(45)"))
                            .null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("email"))
                            .custom(ty(manager, "varchar(255)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        // NULL on a game account, 0/1 on a master account.
                        ColumnDef::new(Alias::new("is_verified"))
                            .custom(ty(manager, "TINYINT"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("created_time"))
                            .custom(ty(manager, "timestamp"))
                            .not_null()
                            .default(dflt(manager, "CURRENT_TIMESTAMP")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("lastactive"))
                            .custom(ty(manager, "bigint"))
                            .not_null()
                            .default(dflt(manager, "'0'")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("accessLevel"))
                            .custom(ty(manager, "TINYINT"))
                            .not_null()
                            .default(dflt(manager, "0")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("lastIP"))
                            .custom(ty(manager, "CHAR(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("lastServer"))
                            .custom(ty(manager, "TINYINT"))
                            .null()
                            .default(dflt(manager, "1")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("pcIp"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop1"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop2"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop3"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop4"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .to_owned(),
            )
            .await?;

        copy_rows(manager, "accounts", "accounts_new").await?;

        manager
            .drop_table(Table::drop().table(Alias::new("accounts")).to_owned())
            .await?;
        manager
            .rename_table(
                Table::rename()
                    .table(Alias::new("accounts_new"), Alias::new("accounts"))
                    .to_owned(),
            )
            .await?;
        manager
            .get_connection()
            .execute_unprepared(master_email_index(manager))
            .await?;
        Ok(())
    }

    /// Master accounts do not survive this: they have no login. Game accounts
    /// are untouched.
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !manager.has_column("accounts", "is_verified").await? {
            return Ok(());
        }
        // PostgreSQL never had the old shape: there `up` only added the index.
        if manager.get_database_backend() == DatabaseBackend::Postgres {
            manager
                .get_connection()
                .execute_unprepared("DROP INDEX IF EXISTS accounts_master_email")
                .await?;
            return Ok(());
        }
        manager
            .create_table(
                Table::create()
                    .table(Alias::new("accounts_old"))
                    .col(
                        ColumnDef::new(Alias::new("login"))
                            .custom(ty(manager, "VARCHAR(45)"))
                            .not_null()
                            .default(dflt(manager, "''")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("password"))
                            .custom(ty(manager, "VARCHAR(45)"))
                            .null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("email"))
                            .custom(ty(manager, "varchar(255)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("created_time"))
                            .custom(ty(manager, "timestamp"))
                            .not_null()
                            .default(dflt(manager, "CURRENT_TIMESTAMP")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("lastactive"))
                            .custom(ty(manager, "bigint"))
                            .not_null()
                            .default(dflt(manager, "'0'")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("accessLevel"))
                            .custom(ty(manager, "TINYINT"))
                            .not_null()
                            .default(dflt(manager, "0")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("lastIP"))
                            .custom(ty(manager, "CHAR(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("lastServer"))
                            .custom(ty(manager, "TINYINT"))
                            .null()
                            .default(dflt(manager, "1")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("pcIp"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop1"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop2"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop3"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("hop4"))
                            .custom(ty(manager, "char(15)"))
                            .null()
                            .default(dflt(manager, "NULL")),
                    )
                    .primary_key(Index::create().col(Alias::new("login")))
                    .to_owned(),
            )
            .await?;

        manager
            .get_connection()
            .execute_unprepared(&format!(
                "INSERT INTO `accounts_old` ({cols}) SELECT {cols} FROM `accounts` \
                 WHERE `login` IS NOT NULL",
                cols = CARRIED
                    .iter()
                    .map(|c| format!("`{c}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ))
            .await?;
        manager
            .drop_table(Table::drop().table(Alias::new("accounts")).to_owned())
            .await?;
        manager
            .rename_table(
                Table::rename()
                    .table(Alias::new("accounts_old"), Alias::new("accounts"))
                    .to_owned(),
            )
            .await?;
        Ok(())
    }
}

async fn copy_rows(manager: &SchemaManager<'_>, from: &str, to: &str) -> Result<(), DbErr> {
    let cols = CARRIED
        .iter()
        .map(|c| format!("`{c}`"))
        .collect::<Vec<_>>()
        .join(", ");
    manager
        .get_connection()
        .execute_unprepared(&format!(
            "INSERT INTO `{to}` ({cols}) SELECT {cols} FROM `{from}`"
        ))
        .await?;
    Ok(())
}
