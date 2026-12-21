//! Salvation's fortress seeds (`dist/db_installer/sql/game`): the 20 rows of
//! `fort.sql` (Cloud Mountain, 113, is commented out there), the fortress
//! residents of `fort_spawnlist.sql` and the garrisons of
//! `fort_siege_guards.sql`. The tables themselves come from the baseline.
//!
//! A `fort` row already present keeps its owner and state. The two spawn
//! tables have no natural key, so each is filled only while it is empty,
//! which keeps `up` idempotent.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::ConnectionTrait;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// `fort.sql`: `(id, name, fortType)`.
const FORTS: &[(i32, &str, i32)] = &[
    (101, "Shanty", 0),
    (102, "Southern", 1),
    (103, "Hive", 0),
    (104, "Valley", 1),
    (105, "Ivory", 0),
    (106, "Narsell", 0),
    (107, "Bayou", 1),
    (108, "White Sands", 0),
    (109, "Borderland", 1),
    (110, "Swamp", 1),
    (111, "Archaic", 0),
    (112, "Floran", 1),
    (114, "Tanor", 0),
    (115, "Dragonspine", 0),
    (116, "Antharas", 1),
    (117, "Western", 1),
    (118, "Hunters", 1),
    (119, "Aaru", 0),
    (120, "Demon", 0),
    (121, "Monastic", 0),
];

/// `(table, rows)`; the first line of `rows` names the columns.
const SPAWNS: &[(&str, &str)] = &[
    ("fort_spawnlist", include_str!("seed/fort_spawnlist.csv")),
    (
        "fort_siege_guards",
        include_str!("seed/fort_siege_guards.csv"),
    ),
];

/// Rows per `INSERT`: SQLite binds at most 32,766 values in a statement.
const CHUNK: usize = 500;

fn col(name: &str) -> Alias {
    Alias::new(name)
}

async fn is_empty(manager: &SchemaManager<'_>, table: &str) -> Result<bool, DbErr> {
    let query = Query::select()
        .expr(Expr::val(1))
        .from(col(table))
        .limit(1)
        .to_owned();
    Ok(manager.get_connection().query_one(&query).await?.is_none())
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    fn use_transaction(&self) -> Option<bool> {
        Some(true)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut forts = Query::insert();
        forts
            .into_table(col("fort"))
            .columns([col("id"), col("name"), col("fortType")]);
        for &(id, name, fort_type) in FORTS {
            forts.values_panic([id.into(), name.into(), fort_type.into()]);
        }
        forts.on_conflict(OnConflict::column(col("id")).do_nothing().to_owned());
        manager.exec_stmt(forts).await?;

        for &(table, csv) in SPAWNS {
            if !is_empty(manager, table).await? {
                continue;
            }
            let mut lines = csv.lines();
            let columns: Vec<Alias> = lines.next().unwrap_or("").split(',').map(col).collect();
            let rows: Vec<Vec<i32>> = lines
                .map(|l| l.split(',').map(|v| v.parse().unwrap_or(0)).collect())
                .collect();
            for chunk in rows.chunks(CHUNK) {
                let mut insert = Query::insert();
                insert.into_table(col(table)).columns(columns.clone());
                for row in chunk {
                    insert.values_panic(row.iter().map(|&v| v.into()));
                }
                manager.exec_stmt(insert).await?;
            }
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in ["fort", "fort_spawnlist", "fort_siege_guards"] {
            manager
                .exec_stmt(Query::delete().from_table(col(table)).to_owned())
                .await?;
        }
        Ok(())
    }
}
