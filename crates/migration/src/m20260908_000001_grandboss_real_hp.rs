//! SQLite stores an integral `decimal(30,15)` value as INTEGER, which sqlx
//! refuses to read as `f64`, failing the whole `SELECT`. `double` converts to
//! REAL; values already stored need the `CAST`.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseBackend, Statement};

#[derive(DeriveMigrationName)]
pub struct Migration;

const CARRIED: &[&str] = &[
    "boss_id",
    "loc_x",
    "loc_y",
    "loc_z",
    "heading",
    "respawn_time",
    "currentHP",
    "currentMP",
    "status",
];

async fn hp_column_type(manager: &SchemaManager<'_>) -> Result<Option<String>, DbErr> {
    let rows = manager
        .get_connection()
        .query_all_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            "PRAGMA table_info(\"grandboss_data\")",
        ))
        .await?;
    for row in rows {
        if row.try_get::<String>("", "name")? == "currentHP" {
            return Ok(Some(row.try_get::<String>("", "type")?));
        }
    }
    Ok(None)
}

async fn rebuild(manager: &SchemaManager<'_>, ty: &str, cast: &str) -> Result<(), DbErr> {
    manager
        .create_table(
            Table::create()
                .table(Alias::new("grandboss_data_new"))
                .col(
                    ColumnDef::new(Alias::new("boss_id"))
                        .custom(Alias::new("smallint"))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(Alias::new("loc_x"))
                        .custom(Alias::new("mediumint"))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(Alias::new("loc_y"))
                        .custom(Alias::new("mediumint"))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(Alias::new("loc_z"))
                        .custom(Alias::new("mediumint"))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(Alias::new("heading"))
                        .custom(Alias::new("mediumint"))
                        .not_null()
                        .default(Expr::cust("'0'")),
                )
                .col(
                    ColumnDef::new(Alias::new("respawn_time"))
                        .custom(Alias::new("bigint"))
                        .not_null()
                        .default(Expr::cust("'0'")),
                )
                .col(
                    ColumnDef::new(Alias::new("currentHP"))
                        .custom(Alias::new(ty))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(Alias::new("currentMP"))
                        .custom(Alias::new(ty))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(Alias::new("status"))
                        .custom(Alias::new("tinyint"))
                        .not_null()
                        .default(Expr::cust("'0'")),
                )
                .primary_key(Index::create().col(Alias::new("boss_id")))
                .to_owned(),
        )
        .await?;

    let cols = CARRIED
        .iter()
        .map(|c| format!("`{c}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let selected = CARRIED
        .iter()
        .map(|c| match *c {
            "currentHP" | "currentMP" => format!("CAST(`{c}` AS {cast})"),
            _ => format!("`{c}`"),
        })
        .collect::<Vec<_>>()
        .join(", ");
    manager
        .get_connection()
        .execute_unprepared(&format!(
            "INSERT INTO `grandboss_data_new` ({cols}) SELECT {selected} FROM `grandboss_data`"
        ))
        .await?;
    manager
        .drop_table(Table::drop().table(Alias::new("grandboss_data")).to_owned())
        .await?;
    manager
        .rename_table(
            Table::rename()
                .table(
                    Alias::new("grandboss_data_new"),
                    Alias::new("grandboss_data"),
                )
                .to_owned(),
        )
        .await?;
    Ok(())
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.get_database_backend() != DatabaseBackend::Sqlite {
            return Ok(());
        }
        let Some(ty) = hp_column_type(manager).await? else {
            return Ok(());
        };
        if ty.to_uppercase().contains("DOUB") {
            return Ok(());
        }
        rebuild(manager, "double", "REAL").await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.get_database_backend() != DatabaseBackend::Sqlite {
            return Ok(());
        }
        let Some(ty) = hp_column_type(manager).await? else {
            return Ok(());
        };
        if !ty.to_uppercase().contains("DOUB") {
            return Ok(());
        }
        // `CAST(… AS NUMERIC)` restores the storage classes of the old column,
        // integral values included.
        rebuild(manager, "decimal(30,15)", "NUMERIC").await
    }
}
