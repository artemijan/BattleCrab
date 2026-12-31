//! `down` drops the new tables only: narrowing `buffer_schemes.skills` again
//! could truncate a stored scheme.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseBackend, Statement};

use crate::dialect::{dflt, ty};

#[derive(DeriveMigrationName)]
pub struct Migration;

const NEW_TABLES: &[&str] = &[
    "character_offline_play",
    "character_offline_play_group",
    "character_transmogs",
    "item_special_abilities",
    "mods_wedding",
    "underground_coliseum",
];

const GRAND_BOSSES: &[(i32, i32, i32, i32, i32, f64, f64)] = &[
    (29001, -21610, 181_594, -5734, 0, 229_898.48, 667.776),
    (29006, 17726, 108_915, -6480, 0, 622_493.583_88, 3793.536),
    (29014, 55024, 17368, -5412, 10126, 622_493.583_88, 3793.536),
    (29020, 116_033, 17447, 10107, -25348, 4_068_372.0, 39960.0),
    (
        29068,
        185_708,
        114_298,
        -8221,
        32768,
        62_802_301.0,
        1_998_000.0,
    ),
    (
        29028,
        -105_200,
        -253_104,
        -15264,
        0,
        62_041_918.0,
        2_248_572.0,
    ),
    (29240, 0, 0, 0, 0, 288_282_589.0, 47100.0),
    (29197, 81208, -182_095, -9895, 0, 512_402_016.0, 47100.0),
    (29118, 0, 0, 0, 0, 4_109_288.0, 1_220_547.0),
    (25286, 185_080, -12613, -5499, 16550, 556_345_880.0, 86847.0),
    (25283, 185_062, -9605, -5499, 15640, 486_021_997.0, 79600.0),
    (26124, 0, 0, 0, 0, 13_945_521.0, 50920.0),
    (29305, 0, 0, 0, 0, 589_355_368.0, 51696.0),
];

fn col(name: &str) -> Alias {
    Alias::new(name)
}

async fn create_new_tables(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let int_zero = |name: &str, declared: &str| {
        ColumnDef::new(col(name))
            .custom(ty(manager, declared))
            .not_null()
            .default(dflt(manager, "0"))
            .to_owned()
    };

    manager
        .create_table(
            Table::create()
                .table(col("character_offline_play"))
                .if_not_exists()
                .col(int_zero("charId", "INT"))
                .col(int_zero("type", "TINYINT"))
                .col(int_zero("id", "INT"))
                .to_owned(),
        )
        .await?;
    manager
        .create_index(
            Index::create()
                .if_not_exists()
                .name("character_offline_play_charId")
                .table(col("character_offline_play"))
                .col(col("charId"))
                .to_owned(),
        )
        .await?;

    manager
        .create_table(
            Table::create()
                .table(col("character_offline_play_group"))
                .if_not_exists()
                .col(int_zero("leaderId", "INT"))
                .col(int_zero("charId", "INT"))
                .col(int_zero("type", "TINYINT"))
                .to_owned(),
        )
        .await?;
    manager
        .create_index(
            Index::create()
                .if_not_exists()
                .name("character_offline_play_group_leaderId")
                .table(col("character_offline_play_group"))
                .col(col("leaderId"))
                .to_owned(),
        )
        .await?;

    manager
        .create_table(
            Table::create()
                .table(col("character_transmogs"))
                .if_not_exists()
                .col(
                    ColumnDef::new(col("owner"))
                        .custom(ty(manager, "VARCHAR(45)"))
                        .not_null(),
                )
                .col(int_zero("itemId", "INT"))
                .primary_key(Index::create().col(col("owner")).col(col("itemId")))
                .to_owned(),
        )
        .await?;

    manager
        .create_table(
            Table::create()
                .table(col("item_special_abilities"))
                .if_not_exists()
                .col(
                    ColumnDef::new(col("objectId"))
                        .custom(ty(manager, "INT"))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(col("type"))
                        .custom(ty(manager, "TINYINT"))
                        .not_null()
                        .default(dflt(manager, "1")),
                )
                .col(
                    ColumnDef::new(col("optionId"))
                        .custom(ty(manager, "INT"))
                        .not_null(),
                )
                .col(int_zero("position", "TINYINT"))
                .primary_key(Index::create().col(col("objectId")).col(col("optionId")))
                .to_owned(),
        )
        .await?;
    manager
        .create_index(
            Index::create()
                .if_not_exists()
                .name("idx_objectId")
                .table(col("item_special_abilities"))
                .col(col("objectId"))
                .to_owned(),
        )
        .await?;

    manager
        .create_table(
            Table::create()
                .table(col("mods_wedding"))
                .if_not_exists()
                .col(
                    ColumnDef::new(col("id"))
                        .integer()
                        .primary_key()
                        .auto_increment(),
                )
                .col(
                    ColumnDef::new(col("player1Id"))
                        .custom(ty(manager, "INT"))
                        .not_null()
                        .default(dflt(manager, "'0'")),
                )
                .col(
                    ColumnDef::new(col("player2Id"))
                        .custom(ty(manager, "INT"))
                        .not_null()
                        .default(dflt(manager, "'0'")),
                )
                .col(
                    ColumnDef::new(col("married"))
                        .custom(ty(manager, "VARCHAR(5)"))
                        .null(),
                )
                .col(
                    ColumnDef::new(col("affianceDate"))
                        .custom(ty(manager, "decimal(20,0)"))
                        .null()
                        .default(dflt(manager, "'0'")),
                )
                .col(
                    ColumnDef::new(col("weddingDate"))
                        .custom(ty(manager, "decimal(20,0)"))
                        .null()
                        .default(dflt(manager, "'0'")),
                )
                .to_owned(),
        )
        .await?;
    for player in ["player1Id", "player2Id"] {
        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name(format!("mods_wedding_{player}"))
                    .table(col("mods_wedding"))
                    .col(col(player))
                    .to_owned(),
            )
            .await?;
    }

    manager
        .create_table(
            Table::create()
                .table(col("underground_coliseum"))
                .if_not_exists()
                .col(
                    ColumnDef::new(col("arenaId"))
                        .custom(ty(manager, "INT"))
                        .not_null(),
                )
                .col(
                    ColumnDef::new(col("leader"))
                        .custom(ty(manager, "VARCHAR(16)"))
                        .not_null(),
                )
                .col(int_zero("wins", "INT"))
                .primary_key(Index::create().col(col("arenaId")))
                .to_owned(),
        )
        .await?;
    Ok(())
}

async fn sqlite_column(
    manager: &SchemaManager<'_>,
    table: &str,
    column: &str,
) -> Result<Option<(String, bool)>, DbErr> {
    let rows = manager
        .get_connection()
        .query_all_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            format!("PRAGMA table_info(\"{table}\")"),
        ))
        .await?;
    for row in rows {
        if row.try_get::<String>("", "name")? == column {
            return Ok(Some((
                row.try_get::<String>("", "type")?,
                row.try_get::<i32>("", "notnull")? == 1,
            )));
        }
    }
    Ok(None)
}

async fn swap_in(
    manager: &SchemaManager<'_>,
    table: &str,
    columns: &[&str],
    select: impl Fn(&str) -> String,
) -> Result<(), DbErr> {
    let new = format!("{table}_new");
    let cols = columns
        .iter()
        .map(|c| format!("`{c}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let selected = columns
        .iter()
        .map(|c| select(c))
        .collect::<Vec<_>>()
        .join(", ");
    manager
        .get_connection()
        .execute_unprepared(&format!(
            "INSERT INTO `{new}` ({cols}) SELECT {selected} FROM `{table}`"
        ))
        .await?;
    manager
        .drop_table(Table::drop().table(col(table)).to_owned())
        .await?;
    manager
        .rename_table(Table::rename().table(col(&new), col(table)).to_owned())
        .await?;
    Ok(())
}

async fn widen_scheme_skills(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    if manager.get_database_backend() == DatabaseBackend::Postgres {
        return manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE \"buffer_schemes\" ALTER COLUMN \"skills\" TYPE VARCHAR(512)",
            )
            .await
            .map(|_| ());
    }
    match sqlite_column(manager, "buffer_schemes", "skills").await? {
        Some((ty, _)) if !ty.eq_ignore_ascii_case("VARCHAR(512)") => {}
        _ => return Ok(()),
    }
    manager
        .create_table(
            Table::create()
                .table(col("buffer_schemes_new"))
                .col(
                    ColumnDef::new(col("object_id"))
                        .custom(ty(manager, "INT"))
                        .not_null()
                        .default(dflt(manager, "'0'")),
                )
                .col(
                    ColumnDef::new(col("scheme_name"))
                        .custom(ty(manager, "VARCHAR(16)"))
                        .not_null()
                        .default(dflt(manager, "'default'")),
                )
                .col(
                    ColumnDef::new(col("skills"))
                        .custom(ty(manager, "VARCHAR(512)"))
                        .not_null(),
                )
                .primary_key(
                    Index::create()
                        .col(col("object_id"))
                        .col(col("scheme_name")),
                )
                .to_owned(),
        )
        .await?;
    swap_in(
        manager,
        "buffer_schemes",
        &["object_id", "scheme_name", "skills"],
        |c| format!("`{c}`"),
    )
    .await
}

async fn shortcut_level_not_null(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    if manager.get_database_backend() == DatabaseBackend::Postgres {
        let db = manager.get_connection();
        for sql in [
            "UPDATE \"character_shortcuts\" SET \"level\" = 0 WHERE \"level\" IS NULL",
            "ALTER TABLE \"character_shortcuts\" ALTER COLUMN \"level\" SET DEFAULT 0",
            "ALTER TABLE \"character_shortcuts\" ALTER COLUMN \"level\" SET NOT NULL",
        ] {
            db.execute_unprepared(sql).await?;
        }
        return Ok(());
    }
    match sqlite_column(manager, "character_shortcuts", "level").await? {
        Some((_, false)) => {}
        _ => return Ok(()),
    }
    let decimal = |name: &str, declared: &str| {
        ColumnDef::new(col(name))
            .custom(ty(manager, declared))
            .not_null()
            .default(dflt(manager, "0"))
            .to_owned()
    };
    manager
        .create_table(
            Table::create()
                .table(col("character_shortcuts_new"))
                .col(decimal("charId", "INT"))
                .col(decimal("slot", "decimal(3)"))
                .col(decimal("page", "decimal(3)"))
                .col(
                    ColumnDef::new(col("type"))
                        .custom(ty(manager, "decimal(3)"))
                        .null(),
                )
                .col(
                    ColumnDef::new(col("shortcut_id"))
                        .custom(ty(manager, "decimal(16)"))
                        .null(),
                )
                .col(decimal("level", "MEDIUMINT"))
                .col(
                    ColumnDef::new(col("sub_level"))
                        .custom(ty(manager, "INT"))
                        .not_null()
                        .default(dflt(manager, "'0'")),
                )
                .col(
                    ColumnDef::new(col("class_index"))
                        .custom(ty(manager, "INT"))
                        .not_null()
                        .default(dflt(manager, "'0'")),
                )
                .primary_key(
                    Index::create()
                        .col(col("charId"))
                        .col(col("slot"))
                        .col(col("page"))
                        .col(col("class_index")),
                )
                .to_owned(),
        )
        .await?;
    swap_in(
        manager,
        "character_shortcuts",
        &[
            "charId",
            "slot",
            "page",
            "type",
            "shortcut_id",
            "level",
            "sub_level",
            "class_index",
        ],
        |c| match c {
            "level" => "COALESCE(`level`, 0)".to_string(),
            _ => format!("`{c}`"),
        },
    )
    .await?;
    // The rebuild drops the baseline's index with the old table.
    manager
        .create_index(
            Index::create()
                .if_not_exists()
                .name("shortcut_id")
                .table(col("character_shortcuts"))
                .col(col("shortcut_id"))
                .to_owned(),
        )
        .await?;
    Ok(())
}

async fn seed_grand_bosses(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut insert = Query::insert();
    insert.into_table(col("grandboss_data")).columns([
        col("boss_id"),
        col("loc_x"),
        col("loc_y"),
        col("loc_z"),
        col("heading"),
        col("currentHP"),
        col("currentMP"),
    ]);
    for &(id, x, y, z, heading, hp, mp) in GRAND_BOSSES {
        insert.values_panic([
            id.into(),
            x.into(),
            y.into(),
            z.into(),
            heading.into(),
            hp.into(),
            mp.into(),
        ]);
    }
    insert.on_conflict(OnConflict::column(col("boss_id")).do_nothing().to_owned());
    manager.exec_stmt(insert).await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    /// One transaction: on SQLite each statement could otherwise run on another
    /// pooled connection, which fails the rename, and a crash mid-copy could
    /// lose the table.
    fn use_transaction(&self) -> Option<bool> {
        Some(true)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_new_tables(manager).await?;
        widen_scheme_skills(manager).await?;
        shortcut_level_not_null(manager).await?;
        seed_grand_bosses(manager).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in NEW_TABLES.iter().rev() {
            manager
                .drop_table(Table::drop().table(col(table)).if_exists().to_owned())
                .await?;
        }
        Ok(())
    }
}
