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

use crate::model::char_data::ItemRow;
use commons::util::now_millis;
use models::entity;

use models::sea_orm::ActiveModelTrait;
use models::sea_orm::ActiveValue::Set;
use models::sea_orm::DatabaseConnection;
use models::sea_orm::DbErr;
use tracing::warn;

/// `characters.createDate` is a `date` column SQLite fills with `date('now')`;
/// the entity carries it as text, so the value is formatted here.
pub(super) fn today() -> String {
    commons::util::format_date(now_millis())
}
/// Runs an insert that the caller treats as best-effort, logging a failure the
/// way the old `exec` helper did.
pub(super) async fn insert_or_warn<A: ActiveModelTrait>(
    db: &DatabaseConnection,
    insert: models::sea_orm::Insert<A>,
) {
    if let Err(e) = insert.exec(db).await {
        warn!("DB thread: insert failed: {e}");
    }
}
/// Logs a failed fire-and-forget write, the way the old `exec` helper did.
///
/// The DB thread must not stop for one bad statement: the game thread has
/// already applied the change in memory and is not waiting for a reply.
pub(crate) fn warn_err<T>(res: Result<T, DbErr>) {
    if let Err(e) = res {
        warn!("DB thread: query failed: {e}");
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
pub(crate) fn character_item_rows() -> models::sea_orm::Condition {
    use models::sea_orm::ColumnTrait;
    models::sea_orm::Condition::any()
        .add(entity::items::Column::Loc.is_null())
        .add(entity::items::Column::Loc.is_not_in(["MAIL", "COMMISSION"]))
}

/// The `ON CONFLICT (object_id)` that lets an [`item_row_model`] insert take
/// over a row the item still has from where it was before: every column the
/// model sets is overwritten.
pub(crate) fn item_row_upsert() -> models::sea_orm::sea_query::OnConflict {
    models::sea_orm::sea_query::OnConflict::column(entity::items::Column::ObjectId)
        .update_columns([
            entity::items::Column::OwnerId,
            entity::items::Column::ItemId,
            entity::items::Column::Count,
            entity::items::Column::EnchantLevel,
            entity::items::Column::Loc,
            entity::items::Column::LocData,
            entity::items::Column::CustomType1,
            entity::items::Column::CustomType2,
            entity::items::Column::ManaLeft,
            entity::items::Column::Time,
        ])
        .to_owned()
}

/// The per-object rows that ride with an item wherever it is stored (Java
/// writes them against the object id whatever the container): its
/// augmentation, soul crystal options, elemental attributes and appearance.
/// Each container's store replaces them for the items it writes.
pub(crate) async fn store_item_extras<C: models::sea_orm::ConnectionTrait>(
    db: &C,
    items: &[ItemRow],
) -> Result<(), DbErr> {
    use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
    // Augmentations, keyed to the item rows just written (the old statement
    // sub-selected the same set).
    entity::item_variations::Entity::delete_many()
        .filter(entity::item_variations::Column::ItemId.is_in(items.iter().map(|it| it.object_id)))
        .exec(db)
        .await?;
    for it in items
        .iter()
        .filter(|it| it.augment_option1 != 0 || it.augment_option2 != 0)
    {
        entity::item_variations::Entity::insert(entity::item_variations::ActiveModel {
            item_id: Set(it.object_id),
            mineral_id: Set(it.augment_mineral),
            option1: Set(it.augment_option1),
            option2: Set(it.augment_option2),
        })
        .exec(db)
        .await?;
    }

    // Soul crystal options, the same way (Java `Item.updateSpecialAbilities`).
    entity::item_special_abilities::Entity::delete_many()
        .filter(
            entity::item_special_abilities::Column::ObjectId
                .is_in(items.iter().map(|it| it.object_id)),
        )
        .exec(db)
        .await?;
    for it in items {
        for (option_id, (r#type, position)) in ensoul_rows(it) {
            entity::item_special_abilities::Entity::insert(
                entity::item_special_abilities::ActiveModel {
                    object_id: Set(it.object_id),
                    r#type: Set(r#type),
                    option_id: Set(option_id),
                    position: Set(position),
                },
            )
            .exec(db)
            .await?;
        }
    }

    // Elemental attributes, the same way (Java `Item.updateItemElementals`).
    entity::item_elementals::Entity::delete_many()
        .filter(entity::item_elementals::Column::ItemId.is_in(items.iter().map(|it| it.object_id)))
        .exec(db)
        .await?;
    for it in items {
        for (element, value) in it.attributes.iter() {
            entity::item_elementals::Entity::insert(entity::item_elementals::ActiveModel {
                item_id: Set(it.object_id),
                elem_type: Set(element.index() as i32),
                elem_value: Set(value),
            })
            .exec(db)
            .await?;
        }
    }

    // Appearance variables (Java `ItemVariables.storeMe`), the three this
    // port keeps; a zero value is not written, which reads back the same.
    entity::item_variables::Entity::delete_many()
        .filter(entity::item_variables::Column::Id.is_in(items.iter().map(|it| it.object_id)))
        .filter(entity::item_variables::Column::Var.is_in([
            crate::db::ITEM_VAR_VISUAL_ID,
            crate::db::ITEM_VAR_APPEARANCE_STONE_ID,
            crate::db::ITEM_VAR_APPEARANCE_LIFE_TIME,
        ]))
        .exec(db)
        .await?;
    for it in items {
        let a = it.appearance;
        for (var, val) in [
            (crate::db::ITEM_VAR_VISUAL_ID, i64::from(a.visual_id)),
            (
                crate::db::ITEM_VAR_APPEARANCE_STONE_ID,
                i64::from(a.stone_id),
            ),
            (crate::db::ITEM_VAR_APPEARANCE_LIFE_TIME, a.life_time),
        ] {
            if val == 0 {
                continue;
            }
            entity::item_variables::Entity::insert(entity::item_variables::ActiveModel {
                id: Set(it.object_id),
                var: Set(var.to_string()),
                val: Set(val.to_string()),
            })
            .exec(db)
            .await?;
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
            rows.insert(option_id, (1, position as i32));
        }
    }
    if it.ensoul_special_option != 0 {
        rows.insert(it.ensoul_special_option, (2, 0));
    }
    rows
}
