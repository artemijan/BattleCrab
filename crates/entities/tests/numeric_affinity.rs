//! A column read as `f64` must be declared `double`: SQLite's `decimal` has
//! NUMERIC affinity, stores whole values as INTEGER, and one such row fails the
//! whole `SELECT`.

#[macro_use]
mod common;

use entities::sea_orm::sea_query::{ColumnType, TableCreateStatement};
use entities::sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, DatabaseBackend, DatabaseConnection,
    EntityName, EntityTrait, Schema, Statement,
};
use migration::testing::migrated_in_memory;

fn affinity(declared: &str) -> &'static str {
    let t = declared.to_uppercase();
    if t.contains("INT") {
        "INTEGER"
    } else if t.contains("CHAR") || t.contains("CLOB") || t.contains("TEXT") {
        "TEXT"
    } else if t.is_empty() || t.contains("BLOB") {
        "BLOB"
    } else if t.contains("REAL") || t.contains("FLOA") || t.contains("DOUB") {
        "REAL"
    } else {
        "NUMERIC"
    }
}

const LOOSE: [(&str, &str); 5] = [
    ("characters", "curHp"),
    ("characters", "curCp"),
    ("characters", "curMp"),
    ("pets", "curHp"),
    ("pets", "curMp"),
];

fn double_columns<E: EntityTrait>(entity: E) -> Vec<String> {
    let statement: TableCreateStatement =
        Schema::new(DatabaseBackend::Sqlite).create_table_from_entity(entity);
    statement
        .get_columns()
        .iter()
        .filter(|col| matches!(col.get_column_type(), Some(ColumnType::Double)))
        .map(migration::ColumnDef::get_column_name)
        .collect()
}

async fn declared_types(db: &DatabaseConnection, table: &str) -> Vec<(String, String)> {
    db.query_all_raw(Statement::from_string(
        DatabaseBackend::Sqlite,
        format!("PRAGMA table_info(\"{table}\")").as_str(),
    ))
    .await
    .unwrap()
    .iter()
    .map(|row| {
        (
            row.try_get::<String>("", "name").unwrap(),
            row.try_get::<String>("", "type").unwrap(),
        )
    })
    .collect()
}

async fn check<E: EntityTrait>(db: &DatabaseConnection, entity: E, table: &str) -> usize {
    let doubles = double_columns(entity);
    let types = declared_types(db, table).await;
    for name in &doubles {
        if LOOSE.contains(&(table, name.as_str())) {
            continue;
        }
        let (_, declared) = types
            .iter()
            .find(|(column, _)| column == name)
            .unwrap_or_else(|| panic!("`{table}` has no column `{name}`"));
        assert_eq!(
            affinity(declared),
            "REAL",
            "`{table}`.`{name}` is `f64` in the entity but declared `{declared}` — an \
             integral value would be stored as INTEGER and fail to decode"
        );
    }
    doubles.len()
}

#[tokio::test]
async fn f64_columns_have_real_affinity() {
    let db = migrated_in_memory().await;
    let mut checked = 0;
    macro_rules! check_all {
        ($($module:ident),* $(,)?) => {{
            $(
                let entity = entities::entity::$module::Entity;
                checked += check(&db, entity, entity.table_name()).await;
            )*
        }};
    }
    every_entity!(check_all);
    assert!(checked > 0, "no f64 column found, so nothing was checked");
}

#[tokio::test]
async fn a_dead_grand_boss_row_still_loads() {
    use entities::entity::grandboss_data;

    let db = migrated_in_memory().await;
    db.execute_unprepared("DELETE FROM `grandboss_data`")
        .await
        .unwrap();

    grandboss_data::ActiveModel {
        boss_id: Set(29001),
        loc_x: Set(-21610),
        loc_y: Set(181_594),
        loc_z: Set(-5734),
        heading: Set(0),
        respawn_time: Set(0),
        current_hp: Set(229_898.48),
        current_mp: Set(667.776),
        status: Set(0),
    }
    .insert(&db)
    .await
    .unwrap();

    grandboss_data::ActiveModel {
        boss_id: Set(29014),
        loc_x: Set(55024),
        loc_y: Set(17368),
        loc_z: Set(-5412),
        heading: Set(10126),
        respawn_time: Set(1_700_000_000_000),
        current_hp: Set(0.0),
        current_mp: Set(0.0),
        status: Set(1),
    }
    .insert(&db)
    .await
    .unwrap();

    db.execute_unprepared(
        "INSERT INTO `grandboss_data` VALUES (29020, 116033, 17447, 10107, -25348, 0, 4068372, 39960, 0)",
    )
    .await
    .unwrap();

    let rows = grandboss_data::Entity::find()
        .all(&db)
        .await
        .expect("the whole table must decode, integral vitals included");
    assert_eq!(
        rows.len(),
        3,
        "every boss comes back, not just the wounded one"
    );

    let orfen = rows.iter().find(|r| r.boss_id == 29014).unwrap();
    assert_eq!(orfen.current_hp, 0.0);
    let baium = rows.iter().find(|r| r.boss_id == 29020).unwrap();
    assert_eq!(baium.current_hp, 4_068_372.0);
}
