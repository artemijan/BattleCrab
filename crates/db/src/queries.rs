//! The `load_*` readers and the handful of writers they sit beside — the
//! only place that speaks sea-orm. Split by the same domains as `commands`.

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

/// `characters.createDate` is a `date` column SQLite fills with `date('now')`;
/// the entity carries it as text, so the value is formatted here.
pub(super) fn today() -> String {
    commons::util::format_date(now_millis())
}

/// The rows `query` finds, each through `map`.
pub(crate) async fn load<E: EntityTrait, R, C: FromIterator<R>>(
    db: &DatabaseConnection,
    query: Select<E>,
    map: impl FnMut(E::Model) -> R,
) -> Result<C, DbErr> {
    Ok(query.all(db).await?.into_iter().map(map).collect())
}

/// [`load`], empty when the table cannot be read (a minimal schema may lack
/// it).
pub(crate) async fn load_or_empty<E: EntityTrait, R, C: FromIterator<R> + Default>(
    db: &DatabaseConnection,
    query: Select<E>,
    map: impl FnMut(E::Model) -> R,
) -> C {
    load(db, query, map).await.unwrap_or_default()
}

/// Inserts `row`, a `Model` or, when some columns keep their defaults, an
/// `ActiveModel`.
pub(crate) async fn insert<A: ActiveModelTrait>(
    c: &impl ConnectionTrait,
    row: impl IntoActiveModel<A>,
) -> Result<(), DbErr> {
    let insert = Insert::one(row.into_active_model());
    insert.exec(c).await.map(drop)
}

/// Inserts `row`, or writes its values over the row that has its primary key.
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

/// Inserts those of `rows` whose primary key is not taken yet.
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

/// `UPDATE … SET cols WHERE` all of `conds`. One statement however many
/// columns: a statement per column would make a half-applied write visible.
///
/// The row is not read first: the game thread holds the authoritative values,
/// so that would be a round trip to learn what is about to be overwritten.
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

/// [`update`] on the row of a table with a one-column key.
pub(crate) async fn update_by_id<E: EntityTrait>(
    c: &impl ConnectionTrait,
    id: i32,
    cols: impl IntoIterator<Item = (E::Column, Expr)>,
) -> Result<(), DbErr> {
    let key = E::PrimaryKey::iter().map(|key| key.into_column().eq(id));
    update::<E>(c, cols, key).await
}

/// `DELETE … WHERE` all of `conds`.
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

/// Logs a failed fire-and-forget write, the way the old `exec` helper did.
///
/// The DB thread must not stop for one bad statement: the game thread has
/// already applied the change in memory and is not waiting for a reply.
pub(crate) fn warn_err<T>(res: Result<T, DbErr>) {
    if let Err(e) = res {
        crate::health::write_failed("query", &e);
    }
}
/// One `items` row as every container flush writes it (player inventory, clan
/// warehouse, offline warehouse, mail attachments). `loc_override` replaces the
/// row's own `(loc, loc_data)` for containers that store a fixed location.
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

/// The `items` rows a character's own containers hold: every location but
/// `MAIL` (a sent letter's attachments, still under the sender) and
/// `COMMISSION` (a listing). The character load reads exactly these and the
/// character save replaces exactly these; the other two belong to the mail
/// and the auction house.
pub(crate) fn character_item_rows() -> Condition {
    Condition::any()
        .add(entity::items::Column::Loc.is_null())
        .add(entity::items::Column::Loc.is_not_in(["MAIL", "COMMISSION"]))
}

/// The per-object rows that ride with an item wherever it is stored (Java
/// writes them against the object id whatever the container): its
/// augmentation, soul crystal options, elemental attributes and appearance.
/// Each container's store replaces them for the items it writes.
pub(crate) async fn store_item_extras(
    c: &impl ConnectionTrait,
    items: &[ItemRow],
) -> Result<(), DbErr> {
    use entity::{item_elementals, item_special_abilities, item_variables, item_variations};
    let ids = || items.iter().map(|it| it.object_id);
    // Augmentations, keyed to the item rows just written (the old statement
    // sub-selected the same set).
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

    // Soul crystal options, the same way (Java `Item.updateSpecialAbilities`).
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

    // Elemental attributes, the same way (Java `Item.updateItemElementals`).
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

    // Appearance variables (Java `ItemVariables.storeMe`), the three this
    // port keeps; a zero value is not written, which reads back the same.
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

/// An item's `item_special_abilities` rows as `option_id → (type, position)`.
///
/// Java writes the slots in order — regular 0, regular 1, special 0 — each as
/// an `INSERT … ON DUPLICATE KEY UPDATE` on the `(objectId, optionId)` key. So
/// an option sitting in two slots at once is one row, and the slot written
/// last owns it: after a relog the item carries that option once. Filing into
/// a map keyed by the option id in the same order gives the same rows.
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
