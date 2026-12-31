#[macro_use]
mod common;

use std::collections::BTreeMap;

use entities::sea_orm::sea_query::TableCreateStatement;
use entities::sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, EntityName, EntityTrait, IdenStatic,
    Iterable, PrimaryKeyToColumn, Schema, Statement,
};

fn entity_columns<E: EntityTrait>(entity: E) -> BTreeMap<String, bool> {
    let schema = Schema::new(DatabaseBackend::Sqlite);
    let statement: TableCreateStatement = schema.create_table_from_entity(entity);
    statement
        .get_columns()
        .iter()
        .map(|col| {
            // Unset `nullable` means nullable.
            let not_null = col.get_column_spec().nullable == Some(false);
            (col.get_column_name(), not_null)
        })
        .collect()
}

async fn table_columns(db: &DatabaseConnection, table: &str) -> BTreeMap<String, bool> {
    let rows = db
        .query_all_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            format!("PRAGMA table_info(\"{table}\")").as_str(),
        ))
        .await
        .unwrap();
    assert!(!rows.is_empty(), "migrations created no table `{table}`");
    rows.iter()
        .map(|row| {
            (
                row.try_get::<String>("", "name").unwrap(),
                row.try_get::<i32>("", "notnull").unwrap() == 1,
            )
        })
        .collect()
}

async fn check<E: EntityTrait>(db: &DatabaseConnection, entity: E, table: &str) {
    let mut entity_cols = entity_columns(entity);
    // `accounts` keys off SQLite's implicit rowid because its `login` is
    // nullable; it is not a real column.
    entity_cols.remove("rowid");
    let db_cols = table_columns(db, table).await;

    let entity_names: Vec<_> = entity_cols.keys().cloned().collect();
    let db_names: Vec<_> = db_cols.keys().cloned().collect();
    assert_eq!(entity_names, db_names, "`{table}`: column sets differ");

    let keys: Vec<String> = E::PrimaryKey::iter()
        .map(|k| k.into_column().as_str().to_string())
        .collect();
    for (name, not_null) in &entity_cols {
        if keys.contains(name) {
            continue;
        }
        assert_eq!(
            *not_null, db_cols[name],
            "`{table}`.`{name}`: entity says NOT NULL = {not_null}, database disagrees"
        );
    }
}

#[tokio::test]
async fn entities_match_the_migrated_schema() {
    let db = migration::testing::migrated_in_memory().await;

    macro_rules! check_all {
        ($($module:ident),* $(,)?) => {{
            $(
                let entity = entities::entity::$module::Entity;
                check(&db, entity, entity.table_name()).await;
            )*
        }};
    }
    every_entity!(check_all);
}

#[test]
fn the_entity_list_is_complete() {
    macro_rules! names {
        ($($module:ident),* $(,)?) => {
            [$(stringify!($module)),*]
        };
    }
    let declared: Vec<&str> = include_str!("../src/entity.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("pub mod ")?.strip_suffix(';'))
        .filter(|&module| module != "prelude")
        .collect();
    assert_eq!(declared, every_entity!(names));
}
