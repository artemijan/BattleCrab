pub(super) mod account;
pub(super) mod character_load;
pub(super) mod character_store;
pub(super) mod clans;
pub(super) mod commerce;
pub(super) mod minigames;
pub(super) mod olympiad;
pub(super) mod residences;
pub(super) mod social;
pub(super) mod world;

use commons::number::ToNumber;
use commons::util::now_millis;
use data::model::char_data::ItemRow;
use entities::entity;

use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::sea_query::{Expr, OnConflict};
use entities::sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, DbErr,
    EntityTrait, Insert, IntoActiveModel, Iterable, PrimaryKeyToColumn, QueryFilter, Select,
};

type PrimaryKey<A> = <<A as ActiveModelTrait>::Entity as EntityTrait>::PrimaryKey;
type Column<A> = <<A as ActiveModelTrait>::Entity as EntityTrait>::Column;

pub(super) fn today() -> String {
    commons::util::format_date(now_millis())
}

pub(crate) async fn load<E: EntityTrait, R, C: FromIterator<R>>(
    db: &DatabaseConnection,
    query: Select<E>,
    map: impl FnMut(E::Model) -> R,
) -> Result<C, DbErr> {
    Ok(query.all(db).await?.into_iter().map(map).collect())
}

pub(crate) async fn load_or_empty<E: EntityTrait, R, C: FromIterator<R> + Default>(
    db: &DatabaseConnection,
    query: Select<E>,
    map: impl FnMut(E::Model) -> R,
) -> C {
    load(db, query, map).await.unwrap_or_default()
}

pub(crate) async fn insert<A: ActiveModelTrait>(
    c: &impl ConnectionTrait,
    row: impl IntoActiveModel<A>,
) -> Result<(), DbErr> {
    let insert = Insert::one(row.into_active_model());
    insert.exec(c).await.map(drop)
}

/// Columns that `row` leaves unset keep what they hold.
pub(crate) async fn upsert<A: ActiveModelTrait>(
    c: &impl ConnectionTrait,
    row: impl IntoActiveModel<A>,
) -> Result<(), DbErr> {
    let row = row.into_active_model();
    let keys = || PrimaryKey::<A>::iter().map(PrimaryKeyToColumn::into_column);
    let values = Column::<A>::iter()
        .filter(|&col| !row.get(col).is_not_set() && PrimaryKey::<A>::from_column(col).is_none());
    let conflict = OnConflict::columns(keys())
        .update_columns(values)
        .to_owned();
    let insert = Insert::one(row).on_conflict(conflict);
    insert.exec(c).await.map(drop)
}

pub(crate) async fn insert_new<A: ActiveModelTrait>(
    c: &impl ConnectionTrait,
    rows: impl IntoIterator<Item = A>,
) -> Result<(), DbErr> {
    let conflict =
        OnConflict::columns(PrimaryKey::<A>::iter().map(PrimaryKeyToColumn::into_column))
            .do_nothing()
            .to_owned();
    let insert = Insert::many(rows).on_conflict(conflict);
    insert.exec_without_returning(c).await.map(drop)
}

/// One statement for all columns: separate statements would make a half-applied
/// write visible.
pub(crate) async fn update<E: EntityTrait>(
    c: &impl ConnectionTrait,
    cols: impl IntoIterator<Item = (E::Column, Expr)>,
    conds: impl IntoIterator<Item = Expr>,
) -> Result<(), DbErr> {
    let mut update = E::update_many();
    for (col, value) in cols {
        update = update.col_expr(col, value);
    }
    for cond in conds {
        update = update.filter(cond);
    }
    update.exec(c).await.map(drop)
}

pub(crate) async fn update_by_id<E: EntityTrait>(
    c: &impl ConnectionTrait,
    id: i32,
    cols: impl IntoIterator<Item = (E::Column, Expr)>,
) -> Result<(), DbErr> {
    let key = E::PrimaryKey::iter().map(|key| key.into_column().eq(id));
    update::<E>(c, cols, key).await
}

pub(crate) async fn delete<E: EntityTrait>(
    c: &impl ConnectionTrait,
    conds: impl IntoIterator<Item = Expr>,
) -> Result<(), DbErr> {
    let mut delete = E::delete_many();
    for cond in conds {
        delete = delete.filter(cond);
    }
    delete.exec(c).await.map(drop)
}

pub(crate) fn warn_err<T>(res: Result<T, DbErr>) {
    if let Err(e) = res {
        crate::health::write_failed("query", &e);
    }
}
pub(crate) fn item_row_model(
    owner_id: i32,
    it: &ItemRow,
    loc_override: Option<(&str, i32)>,
) -> entity::items::ActiveModel {
    let (loc, loc_data) = match loc_override {
        Some((loc, loc_data)) => (loc.to_string(), loc_data),
        None => (it.loc.clone(), it.loc_data),
    };
    entity::items::ActiveModel {
        owner_id: Set(Some(owner_id)),
        object_id: Set(it.object_id),
        item_id: Set(Some(it.item_id)),
        count: Set(it.count),
        enchant_level: Set(Some(it.enchant_level)),
        loc: Set(Some(loc)),
        loc_data: Set(Some(loc_data)),
        custom_type1: Set(Some(it.custom_type1)),
        custom_type2: Set(Some(it.custom_type2)),
        mana_left: Set(it.mana_left),
        time: Set(it.time),
        ..Default::default()
    }
}

/// Every location but `MAIL` and `COMMISSION`: the character load reads exactly
/// these rows and the save replaces exactly these.
pub(crate) fn character_item_rows() -> Condition {
    Condition::any()
        .add(entity::items::Column::Loc.is_null())
        .add(entity::items::Column::Loc.is_not_in(["MAIL", "COMMISSION"]))
}

pub(crate) async fn store_item_extras(
    c: &impl ConnectionTrait,
    items: &[ItemRow],
) -> Result<(), DbErr> {
    use entity::{item_elementals, item_special_abilities, item_variables, item_variations};
    let ids = || items.iter().map(|it| it.object_id);
    delete::<item_variations::Entity>(c, [item_variations::Column::ItemId.is_in(ids())]).await?;
    for it in items
        .iter()
        .filter(|it| it.augment_option1 != 0 || it.augment_option2 != 0)
    {
        let row = item_variations::Model {
            item_id: it.object_id,
            mineral_id: it.augment_mineral,
            option1: it.augment_option1,
            option2: it.augment_option2,
        };
        insert(c, row).await?;
    }

    let abilities = item_special_abilities::Column::ObjectId.is_in(ids());
    delete::<item_special_abilities::Entity>(c, [abilities]).await?;
    for it in items {
        for (option_id, (r#type, position)) in ensoul_rows(it) {
            let row = item_special_abilities::Model {
                object_id: it.object_id,
                r#type,
                option_id,
                position,
            };
            insert(c, row).await?;
        }
    }

    delete::<item_elementals::Entity>(c, [item_elementals::Column::ItemId.is_in(ids())]).await?;
    for it in items {
        for (element, elem_value) in it.attributes.iter() {
            let row = item_elementals::Model {
                item_id: it.object_id,
                elem_type: element.index().to_i32(),
                elem_value,
            };
            insert(c, row).await?;
        }
    }

    let ours = [
        item_variables::Column::Id.is_in(ids()),
        item_variables::Column::Var.is_in([
            crate::ITEM_VAR_VISUAL_ID,
            crate::ITEM_VAR_APPEARANCE_STONE_ID,
            crate::ITEM_VAR_APPEARANCE_LIFE_TIME,
        ]),
    ];
    delete::<item_variables::Entity>(c, ours).await?;
    for it in items {
        let a = it.appearance;
        for (var, val) in [
            (crate::ITEM_VAR_VISUAL_ID, i64::from(a.visual_id)),
            (crate::ITEM_VAR_APPEARANCE_STONE_ID, i64::from(a.stone_id)),
            (crate::ITEM_VAR_APPEARANCE_LIFE_TIME, a.life_time),
        ] {
            if val == 0 {
                continue;
            }
            let row = item_variables::Model {
                id: it.object_id,
                var: var.to_string(),
                val: val.to_string(),
            };
            insert(c, row).await?;
        }
    }
    Ok(())
}

/// Keyed by option id: an option in two slots is one row, and the slot written
/// last owns it.
fn ensoul_rows(it: &ItemRow) -> std::collections::BTreeMap<i32, (i32, i32)> {
    let mut rows = std::collections::BTreeMap::new();
    for (position, &option_id) in it.ensoul_options.iter().enumerate() {
        if option_id != 0 {
            rows.insert(option_id, (1, position.to_i32()));
        }
    }
    if it.ensoul_special_option != 0 {
        rows.insert(it.ensoul_special_option, (2, 0));
    }
    rows
}
