//! Essence's game schema on top of Salvation's
//! (`L2J_Mobius_Essence_10.1_SamuraiCrow/dist/sql/game`).
//!
//! - **29 new tables** ([`NEW_TABLES`]), transcribed from the DDL the way the
//!   baseline was: `UNSIGNED` and integer display widths dropped. Their
//!   systems arrive in later milestones (docs/PLAN_ESSENCE.md).
//!   `character_revenge_history` and `item_restore` declare no primary key and
//!   get none here; their entities carry logical keys.
//! - **Six new columns:** `characters.deaths`/`kills`, `clan_data.exp`,
//!   `castle.dynamicTreasury`, `heroes.legend_count` and
//!   `item_variations.option3`.
//! - **Widenings:** `character_macroses.commands` to `VARCHAR(1255)` and
//!   `pets.name` to `VARCHAR(36)`, on PostgreSQL only. SQLite never enforces a
//!   `VARCHAR` length, so a rebuild there would change nothing a query can
//!   see. The class-id columns Essence widens to `SMALLINT`, and
//!   `characters.maxHp`/`curHp`, are already wide enough on both backends.
//! - **`underground_coliseum`** is dropped. Essence does not ship it.
//! - **Seeds.** `grandboss_data` gets Essence's six rows, `INSERT IGNORE`-style,
//!   which brings Zaken back. Queen Ant and Orfen moved lairs: a row that
//!   still holds Salvation's seed location is moved to Essence's, because
//!   both scripts respawn a living boss where its row says. Rows for bosses
//!   Essence lacks are left alone, as the Salvation migration did; nothing
//!   spawns them. `castle` and `fort` are cut to Essence's residences: Giran
//!   and Goddard, and the Orc Fortress. Both managers build their residences
//!   from these rows.
//!
//! Essence's `fort.sql` puts a timestamp in the Orc Fortress's `owner`
//! column. That overflows `INT`, and a clamped value would make `Fort.load`
//! look up a clan that does not exist. The seed here writes 0, the unowned
//! fortress that row was evidently meant to be.
//!
//! `down` drops the 29 tables and puts `underground_coliseum` back empty. The
//! new columns stay, as inert to the Salvation code as its own seed rows.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseBackend};

use crate::dialect::{dflt, ty};
use crate::m20261028_000001_salvation::{col, create_underground_coliseum, sqlite_column};

#[derive(DeriveMigrationName)]
pub struct Migration;

struct NewTable {
    name: &'static str,
    /// `(name, declared type, NOT NULL, default)`.
    columns: &'static [(&'static str, &'static str, bool, Option<&'static str>)],
    key: &'static [&'static str],
}

/// Dropped in reverse order by `down`.
const NEW_TABLES: &[NewTable] = &[
    NewTable {
        name: "achievement_box",
        columns: &[
            ("charId", "INT", true, None),
            ("box_owned", "INT", true, Some("1")),
            ("monster_point", "INT", true, Some("0")),
            ("pvp_point", "INT", true, Some("0")),
            ("pending_box", "INT", true, Some("0")),
            ("open_time", "BIGINT", true, Some("0")),
            ("box_state_slot_1", "INT", true, Some("1")),
            ("boxtype_slot_1", "INT", true, Some("0")),
            ("box_state_slot_2", "INT", true, Some("0")),
            ("boxtype_slot_2", "INT", true, Some("0")),
            ("box_state_slot_3", "INT", true, Some("0")),
            ("boxtype_slot_3", "INT", true, Some("0")),
            ("box_state_slot_4", "INT", true, Some("0")),
            ("boxtype_slot_4", "INT", true, Some("0")),
        ],
        key: &["charId"],
    },
    NewTable {
        name: "aden_laboratory",
        columns: &[
            ("charId", "INT", true, None),
            ("bossId", "INT", true, None),
            ("unlockedPage", "INT", true, None),
            ("openedCardsCount", "INT", true, None),
            ("specialDrawnOptions", "TEXT", false, None),
            ("specialConfirmedOptions", "TEXT", false, None),
            ("transcendLevel", "INT", true, None),
        ],
        key: &["charId", "bossId"],
    },
    NewTable {
        name: "black_coupon",
        columns: &[
            ("owner_id", "INT", true, None),
            ("item_id", "INT", true, None),
            ("enchant_level", "SMALLINT", true, None),
            ("add_time", "BIGINT", true, None),
        ],
        key: &["owner_id", "item_id", "enchant_level", "add_time"],
    },
    NewTable {
        name: "character_gacha_history",
        columns: &[
            ("char_id", "INT", true, None),
            ("item_id", "INT", false, None),
            ("item_count", "BIGINT", false, None),
            ("item_enchant", "INT", false, None),
            ("item_rank", "INT", false, Some("1")),
            ("receive_time", "BIGINT", true, None),
        ],
        key: &["char_id", "receive_time"],
    },
    NewTable {
        name: "character_potens",
        columns: &[
            ("charId", "INT", true, Some("0")),
            ("slot_position", "INT", true, Some("0")),
            ("poten_id", "INT", true, Some("0")),
            ("enchant_level", "INT", true, Some("0")),
            ("enchant_exp", "INT", true, Some("0")),
            ("unlock_slot", "INT", true, Some("0")),
        ],
        key: &["charId", "slot_position"],
    },
    NewTable {
        name: "character_purge",
        columns: &[
            ("charId", "INT", true, Some("0")),
            ("category", "INT", true, Some("0")),
            ("points", "INT", true, Some("0")),
            ("keys", "INT", true, Some("0")),
            ("remainingKeys", "INT", true, Some("0")),
        ],
        key: &["charId", "category"],
    },
    NewTable {
        name: "character_random_craft",
        columns: &[
            ("charId", "INT", true, Some("0")),
            ("random_craft_full_points", "INT", true, Some("0")),
            ("random_craft_points", "INT", true, Some("0")),
            ("sayha_roll", "TINYINT", true, Some("0")),
            ("item_1_id", "INT", true, Some("0")),
            ("item_1_count", "BIGINT", true, Some("0")),
            ("item_1_locked", "TINYINT", true, Some("0")),
            ("item_1_lock_left", "INT", true, Some("0")),
            ("item_2_id", "INT", true, Some("0")),
            ("item_2_count", "BIGINT", true, Some("0")),
            ("item_2_locked", "TINYINT", true, Some("0")),
            ("item_2_lock_left", "INT", true, Some("0")),
            ("item_3_id", "INT", true, Some("0")),
            ("item_3_count", "BIGINT", true, Some("0")),
            ("item_3_locked", "TINYINT", true, Some("0")),
            ("item_3_lock_left", "INT", true, Some("0")),
            ("item_4_id", "INT", true, Some("0")),
            ("item_4_count", "BIGINT", true, Some("0")),
            ("item_4_locked", "TINYINT", true, Some("0")),
            ("item_4_lock_left", "INT", true, Some("0")),
            ("item_5_id", "INT", true, Some("0")),
            ("item_5_count", "BIGINT", true, Some("0")),
            ("item_5_locked", "TINYINT", true, Some("0")),
            ("item_5_lock_left", "INT", true, Some("0")),
        ],
        key: &["charId"],
    },
    NewTable {
        name: "character_ranking_history",
        columns: &[
            ("charId", "INT", true, None),
            ("day", "INT", true, None),
            ("ranking", "INT", true, None),
            ("exp", "BIGINT", true, None),
        ],
        key: &["charId", "day"],
    },
    NewTable {
        name: "character_revenge_history",
        columns: &[
            ("charId", "INT", true, None),
            ("type", "INT", true, None),
            ("killer_name", "VARCHAR(35)", false, None),
            ("killer_clan", "VARCHAR(45)", false, None),
            ("killer_level", "INT", true, None),
            ("killer_race", "INT", true, Some("0")),
            ("killer_class", "INT", true, Some("0")),
            ("victim_name", "VARCHAR(35)", false, None),
            ("victim_clan", "VARCHAR(45)", false, None),
            ("victim_level", "INT", true, None),
            ("victim_race", "INT", true, Some("0")),
            ("victim_class", "INT", true, Some("0")),
            ("shared", "TINYINT", true, Some("0")),
            ("show_location_remaining", "INT", true, Some("0")),
            ("teleport_remaining", "INT", true, Some("0")),
            ("shared_teleport_remaining", "INT", true, Some("0")),
            ("kill_time", "BIGINT", true, None),
            ("share_time", "BIGINT", true, None),
        ],
        key: &[],
    },
    NewTable {
        name: "character_spirits",
        columns: &[
            ("charId", "INT", true, None),
            ("type", "TINYINT", true, None),
            ("level", "TINYINT", true, Some("1")),
            ("stage", "TINYINT", true, Some("0")),
            ("experience", "BIGINT", true, Some("0")),
            ("attack_points", "TINYINT", true, Some("0")),
            ("defense_points", "TINYINT", true, Some("0")),
            ("crit_rate_points", "TINYINT", true, Some("0")),
            ("crit_damage_points", "TINYINT", true, Some("0")),
            ("in_use", "BOOLEAN", true, Some("FALSE")),
        ],
        key: &["charId", "type"],
    },
    NewTable {
        name: "character_surveillances",
        columns: &[
            ("charId", "INT", true, None),
            ("targetId", "INT", true, None),
        ],
        key: &["charId", "targetId"],
    },
    NewTable {
        name: "clan_dungeon_ranking",
        columns: &[("charId", "INT", true, None), ("points", "INT", true, None)],
        key: &["charId"],
    },
    NewTable {
        name: "clan_mercenary",
        columns: &[
            ("player_id", "INT", true, Some("0")),
            ("clan_id", "INT", true, Some("0")),
            ("player_name", "VARCHAR(35)", true, None),
            ("classid", "TINYINT", true, None),
        ],
        key: &["player_id"],
    },
    NewTable {
        name: "collection_favorites",
        columns: &[
            ("accountName", "VARCHAR(45)", true, Some("''")),
            ("collectionId", "INT", true, Some("0")),
        ],
        key: &["accountName", "collectionId"],
    },
    NewTable {
        name: "collections",
        columns: &[
            ("accountName", "VARCHAR(45)", true, Some("''")),
            ("itemId", "INT", true, Some("0")),
            ("collectionId", "INT", true, Some("0")),
            ("index", "TINYINT", true, Some("0")),
        ],
        key: &["accountName", "collectionId", "index"],
    },
    NewTable {
        name: "enchant_challenge_points",
        columns: &[
            ("charId", "INT", true, Some("0")),
            ("groupId", "INT", true, None),
            ("points", "INT", true, None),
        ],
        key: &["charId", "groupId"],
    },
    NewTable {
        name: "enchant_challenge_points_recharges",
        columns: &[
            ("charId", "INT", true, Some("0")),
            ("groupId", "INT", true, Some("0")),
            ("optionIndex", "INT", true, None),
            ("count", "INT", true, None),
        ],
        key: &["charId", "groupId", "optionIndex"],
    },
    NewTable {
        name: "huntpass",
        columns: &[
            ("account_name", "VARCHAR(45)", true, Some("''")),
            ("current_step", "INT", true, Some("0")),
            ("points", "INT", true, Some("0")),
            ("reward_step", "INT", true, Some("0")),
            ("is_premium", "BOOLEAN", true, Some("FALSE")),
            ("premium_reward_step", "INT", true, Some("0")),
            ("sayha_points_available", "INT", true, Some("0")),
            ("sayha_points_used", "INT", true, Some("0")),
            ("unclaimed_reward", "BOOLEAN", true, Some("FALSE")),
        ],
        key: &["account_name"],
    },
    NewTable {
        name: "item_restore",
        columns: &[
            ("ownerId", "INT", true, None),
            ("objectId", "INT", true, None),
            ("dateLost", "DATETIME", true, None),
            ("killerObj", "INT", true, None),
        ],
        key: &[],
    },
    NewTable {
        name: "item_transaction_history",
        columns: &[
            ("created_time", "BIGINT", true, None),
            ("item_id", "INT", true, None),
            ("transaction_type", "INT", true, None),
            ("enchant_level", "INT", true, None),
            ("price", "BIGINT", true, None),
            ("count", "BIGINT", true, None),
        ],
        key: &["created_time"],
    },
    NewTable {
        name: "leonas_dungeon_ranking",
        columns: &[("charId", "INT", true, None), ("points", "INT", true, None)],
        key: &["charId"],
    },
    NewTable {
        name: "mable_game",
        columns: &[
            ("account_name", "VARCHAR(191)", true, None),
            ("round", "INT", true, None),
            ("current_cell_id", "INT", true, None),
            ("remain_common_dice", "INT", true, None),
            ("remain_prison_rolls", "INT", true, None),
        ],
        key: &["account_name"],
    },
    NewTable {
        name: "pet_evolves",
        columns: &[
            ("itemObjId", "BIGINT", true, Some("'0'")),
            ("index", "INT", true, Some("'0'")),
            ("level", "INT", true, Some("'0'")),
        ],
        key: &["itemObjId", "index", "level"],
    },
    NewTable {
        name: "pet_skills",
        columns: &[
            ("petObjItemId", "INT", true, Some("0")),
            ("skillId", "INT", true, Some("0")),
            ("skillLevel", "INT", true, Some("1")),
        ],
        key: &["petObjItemId", "skillId", "skillLevel"],
    },
    NewTable {
        name: "prisoners",
        columns: &[
            ("charId", "INT", true, Some("0")),
            ("sentenceTime", "BIGINT", true, Some("'0'")),
            ("timeSpent", "BIGINT", true, Some("'0'")),
            ("zoneId", "INT", true, Some("0")),
            ("bailAmount", "INT", true, Some("0")),
        ],
        key: &["charId"],
    },
    NewTable {
        name: "rebirth_system",
        columns: &[
            ("charId", "INT", true, None),
            ("rebirthCount", "INT", true, Some("0")),
            ("selectedSkills", "VARCHAR(255)", true, Some("''")),
        ],
        key: &["charId"],
    },
    NewTable {
        name: "relic_collections",
        columns: &[
            ("accountName", "VARCHAR(45)", true, Some("''")),
            ("relicId", "INT", true, Some("0")),
            ("relicLevel", "INT", true, None),
            ("relicCollectionId", "INT", true, Some("0")),
            ("index", "TINYINT", true, None),
        ],
        key: &["accountName", "relicCollectionId", "index"],
    },
    NewTable {
        name: "relics",
        columns: &[
            ("accountName", "VARCHAR(45)", true, Some("''")),
            ("relicId", "INT", true, Some("0")),
            ("relicLevel", "INT", true, Some("0")),
            ("relicCount", "INT", true, None),
            ("relicIndex", "INT", true, Some("0")),
            ("relicSummonTime", "BIGINT", true, Some("0")),
        ],
        key: &["accountName", "relicId", "relicIndex"],
    },
    NewTable {
        name: "world_exchange_items",
        columns: &[
            ("world_exchange_id", "INT", true, Some("0")),
            ("item_object_id", "INT", true, Some("0")),
            ("item_status", "SMALLINT", true, None),
            ("category_id", "SMALLINT", true, None),
            ("price", "BIGINT", true, Some("0")),
            ("old_owner_id", "INT", true, Some("0")),
            ("start_time", "BIGINT", true, Some("'0'")),
            ("end_time", "BIGINT", true, Some("'0'")),
        ],
        key: &["world_exchange_id"],
    },
];

/// `(table, column, declared type, NOT NULL, default)`.
const NEW_COLUMNS: &[(&str, &str, &str, bool, Option<&str>)] = &[
    ("characters", "deaths", "SMALLINT", true, Some("0")),
    ("characters", "kills", "SMALLINT", true, Some("0")),
    ("clan_data", "exp", "INT", false, None),
    ("castle", "dynamicTreasury", "BIGINT", true, Some("0")),
    ("heroes", "legend_count", "decimal(3,0)", true, Some("0")),
    ("item_variations", "option3", "INT", true, Some("0")),
];

/// `grandboss_data.sql`'s seed: `(boss_id, x, y, z, heading, hp, mp)`.
const GRAND_BOSSES: &[(i32, i32, i32, i32, i32, f64, f64)] = &[
    (29001, 93069, 8925, -3904, 0, 229898.48, 667.776), // Queen Ant
    (29006, 17726, 108915, -6480, 0, 622493.58388, 3793.536), // Core
    (29014, 64418, 29467, -3792, 10126, 622493.58388, 3793.536), // Orfen
    (29020, 116033, 17447, 10107, -25348, 4068372.0, 39960.0), // Baium
    (29022, 52207, 217230, -3341, 0, 28531442.0, 12240.0), // Zaken
    (29068, 185708, 114298, -8221, 32768, 62802301.0, 1998000.0), // Antharas
];

/// Bosses whose lair moved: `(boss_id, Salvation's seed (x, y, z))`.
const MOVED_LAIRS: &[(i32, (i32, i32, i32))] = &[
    (29001, (-21610, 181594, -5734)), // Queen Ant
    (29014, (55024, 17368, -5412)),   // Orfen
];

/// `castle.sql`: `(id, name)`. Every other column takes its default.
const CASTLES: &[(i32, &str)] = &[(3, "Giran"), (7, "Goddard")];

/// `fort.sql`: `(id, name, siegeDate, lastOwnedTime, fortType)`.
const FORTS: &[(i32, &str, i64, i64, i32)] =
    &[(122, "OrcFortess", 1678669354990, 1678658554957, 1)];

async fn create_new_tables(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    for table in NEW_TABLES {
        let mut create = Table::create();
        create.table(col(table.name)).if_not_exists();
        for &(name, declared, not_null, default) in table.columns {
            let mut def = ColumnDef::new(col(name));
            def.custom(ty(manager, declared));
            if not_null {
                def.not_null();
            } else {
                def.null();
            }
            if let Some(raw) = default {
                def.default(dflt(manager, raw));
            }
            create.col(def);
        }
        if !table.key.is_empty() {
            let mut key = Index::create();
            for name in table.key {
                key.col(col(name));
            }
            create.primary_key(&mut key);
        }
        manager.create_table(create).await?;
    }
    Ok(())
}

async fn add_columns(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let postgres = manager.get_database_backend() == DatabaseBackend::Postgres;
    for &(table, name, declared, not_null, default) in NEW_COLUMNS {
        if !postgres && sqlite_column(manager, table, name).await?.is_some() {
            continue;
        }
        let mut def = ColumnDef::new(col(name));
        def.custom(ty(manager, declared));
        if not_null {
            def.not_null();
        } else {
            def.null();
        }
        if let Some(raw) = default {
            def.default(dflt(manager, raw));
        }
        let mut alter = Table::alter();
        alter.table(col(table));
        if postgres {
            alter.add_column_if_not_exists(&mut def);
        } else {
            alter.add_column(&mut def);
        }
        manager.alter_table(alter).await?;
    }
    Ok(())
}

async fn widen_columns(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    if manager.get_database_backend() != DatabaseBackend::Postgres {
        return Ok(());
    }
    let db = manager.get_connection();
    for sql in [
        "ALTER TABLE \"character_macroses\" ALTER COLUMN \"commands\" TYPE VARCHAR(1255)",
        "ALTER TABLE \"pets\" ALTER COLUMN \"name\" TYPE VARCHAR(36)",
    ] {
        db.execute_unprepared(sql).await?;
    }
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
    manager.exec_stmt(insert).await?;

    for &(id, (x, y, z)) in MOVED_LAIRS {
        let &(_, nx, ny, nz, _, _, _) = GRAND_BOSSES.iter().find(|b| b.0 == id).unwrap();
        let update = Query::update()
            .table(col("grandboss_data"))
            .value(col("loc_x"), nx)
            .value(col("loc_y"), ny)
            .value(col("loc_z"), nz)
            .and_where(Expr::col(col("boss_id")).eq(id))
            .and_where(Expr::col(col("loc_x")).eq(x))
            .and_where(Expr::col(col("loc_y")).eq(y))
            .and_where(Expr::col(col("loc_z")).eq(z))
            .to_owned();
        manager.exec_stmt(update).await?;
    }
    Ok(())
}

async fn seed_residences(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let castle_ids: Vec<i32> = CASTLES.iter().map(|c| c.0).collect();
    manager
        .exec_stmt(
            Query::delete()
                .from_table(col("castle"))
                .and_where(Expr::col(col("id")).is_not_in(castle_ids))
                .to_owned(),
        )
        .await?;
    let mut insert = Query::insert();
    insert
        .into_table(col("castle"))
        .columns([col("id"), col("name")]);
    for &(id, name) in CASTLES {
        insert.values_panic([id.into(), name.into()]);
    }
    insert.on_conflict(OnConflict::column(col("id")).do_nothing().to_owned());
    manager.exec_stmt(insert).await?;

    let fort_ids: Vec<i32> = FORTS.iter().map(|f| f.0).collect();
    manager
        .exec_stmt(
            Query::delete()
                .from_table(col("fort"))
                .and_where(Expr::col(col("id")).is_not_in(fort_ids))
                .to_owned(),
        )
        .await?;
    let mut insert = Query::insert();
    insert.into_table(col("fort")).columns([
        col("id"),
        col("name"),
        col("siegeDate"),
        col("lastOwnedTime"),
        col("fortType"),
    ]);
    for &(id, name, siege_date, last_owned, fort_type) in FORTS {
        insert.values_panic([
            id.into(),
            name.into(),
            siege_date.into(),
            last_owned.into(),
            fort_type.into(),
        ]);
    }
    insert.on_conflict(OnConflict::column(col("id")).do_nothing().to_owned());
    manager.exec_stmt(insert).await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    /// One transaction on every backend, as in the Salvation migration.
    fn use_transaction(&self) -> Option<bool> {
        Some(true)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_new_tables(manager).await?;
        add_columns(manager).await?;
        widen_columns(manager).await?;
        manager
            .drop_table(
                Table::drop()
                    .table(col("underground_coliseum"))
                    .if_exists()
                    .to_owned(),
            )
            .await?;
        seed_grand_bosses(manager).await?;
        seed_residences(manager).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in NEW_TABLES.iter().rev() {
            manager
                .drop_table(Table::drop().table(col(table.name)).if_exists().to_owned())
                .await?;
        }
        create_underground_coliseum(manager).await
    }
}
