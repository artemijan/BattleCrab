use super::super::GroundItemRow;
use super::warn_err;
use entities::entity;

use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryOrder, QuerySelect, TransactionTrait};
use tracing::{error, warn};

#[derive(Debug, Clone, Copy)]
pub struct NpcRespawnRow {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// Unix millis when the boss is due back; 0 while it is alive.
    pub respawn_time: i64,
    pub cur_hp: f64,
    pub cur_mp: f64,
}
/// A failure must be logged: an empty result looks like having no raid bosses,
/// and they would silently stay unspawned.
pub(crate) async fn load_npc_respawns(db: &DatabaseConnection) -> Vec<NpcRespawnRow> {
    match entity::npc_respawns::Entity::find().all(db).await {
        Ok(rows) => rows
            .into_iter()
            .map(|row| NpcRespawnRow {
                npc_id: row.id,
                x: row.x,
                y: row.y,
                z: row.z,
                heading: row.heading,
                respawn_time: row.respawn_time,
                cur_hp: row.current_hp,
                cur_mp: row.current_mp,
            })
            .collect(),
        Err(e) => {
            warn!("load_npc_respawns: {e}; no raid boss will be restored");
            Vec::new()
        }
    }
}
pub(crate) async fn load_instance_times(db: &DatabaseConnection) -> Vec<(i32, i32, i64)> {
    match entity::character_instance_time::Entity::find()
        .all(db)
        .await
    {
        Ok(rows) => rows
            .into_iter()
            .map(|r| (r.char_id, r.instance_id, r.time))
            .collect(),
        Err(e) => {
            warn!("load_instance_times: {e}; no instance re-entry penalty restored");
            Vec::new()
        }
    }
}

/// Object ids are one pool, so the next one must clear every table that stores
/// one, not only `characters` and `items`. A failure is logged loudly and never
/// read as "no rows", or ids already in use would be handed out again.
pub(crate) async fn load_next_id(db: &DatabaseConnection, first_object_id: i64) -> i64 {
    async fn max_of<E: EntityTrait>(db: &DatabaseConnection, col: E::Column, what: &str) -> i64 {
        match E::find()
            .select_only()
            .column_as(col.max(), "m")
            .into_tuple::<Option<i32>>()
            .one(db)
            .await
        {
            Ok(max) => max.flatten().map_or(0, i64::from),
            Err(e) => {
                error!("load_next_id: cannot read the highest {what} id: {e}");
                0
            }
        }
    }
    let max_char =
        max_of::<entity::characters::Entity>(db, entity::characters::Column::CharId, "character")
            .await;
    let max_item =
        max_of::<entity::items::Entity>(db, entity::items::Column::ObjectId, "item").await;
    let max_clan =
        max_of::<entity::clan_data::Entity>(db, entity::clan_data::Column::ClanId, "clan").await;
    let max_ground = max_of::<entity::itemsonground::Entity>(
        db,
        entity::itemsonground::Column::ObjectId,
        "ground item",
    )
    .await;
    let max_message =
        max_of::<entity::messages::Entity>(db, entity::messages::Column::MessageId, "message")
            .await;
    let highest = max_char
        .max(max_item)
        .max(max_clan)
        .max(max_ground)
        .max(max_message);
    (highest + 1).max(first_object_id)
}
/// A failure must be logged: an empty result reads as "no grand bosses".
pub(crate) async fn load_grandboss_data(
    db: &DatabaseConnection,
) -> Vec<data::model::grand_boss::GrandBoss> {
    match entity::grandboss_data::Entity::find()
        .order_by_asc(entity::grandboss_data::Column::BossId)
        .all(db)
        .await
    {
        Ok(rows) => rows
            .into_iter()
            .map(|r| data::model::grand_boss::GrandBoss {
                boss_id: r.boss_id,
                loc_x: r.loc_x,
                loc_y: r.loc_y,
                loc_z: r.loc_z,
                heading: r.heading,
                respawn_time: r.respawn_time,
                current_hp: r.current_hp,
                current_mp: r.current_mp,
                status: r.status,
            })
            .collect(),
        Err(e) => {
            warn!("load_grandboss_data: {e}; no grand boss will be spawned");
            Vec::new()
        }
    }
}
pub(crate) async fn load_ground_items(db: &DatabaseConnection) -> Vec<GroundItemRow> {
    match entity::itemsonground::Entity::find().all(db).await {
        Ok(rows) => rows
            .into_iter()
            .map(|r| GroundItemRow {
                object_id: r.object_id,
                item_id: r.item_id.unwrap_or(0),
                count: r.count,
                enchant_level: r.enchant_level.unwrap_or(0),
                x: r.x.unwrap_or(0),
                y: r.y.unwrap_or(0),
                z: r.z.unwrap_or(0),
                drop_time_ms: r.drop_time,
                equipable: r.equipable.unwrap_or(0) != 0,
            })
            .collect(),
        Err(e) => {
            warn!("load_ground_items: {e}");
            Vec::new()
        }
    }
}
pub(crate) async fn clear_ground_items(db: &DatabaseConnection) {
    warn_err(entity::itemsonground::Entity::delete_many().exec(db).await);
}
pub(crate) async fn store_ground_items(db: &DatabaseConnection, items: &[GroundItemRow]) {
    clear_ground_items(db).await;
    if items.is_empty() {
        return;
    }
    let Ok(tx) = db.begin().await else {
        crate::health::writes_failed().incr();
        warn!("store_ground_items: could not open a transaction");
        return;
    };
    for it in items {
        warn_err(
            entity::itemsonground::Entity::insert(entity::itemsonground::ActiveModel {
                object_id: Set(it.object_id),
                item_id: Set(Some(it.item_id)),
                count: Set(it.count),
                enchant_level: Set(Some(it.enchant_level)),
                x: Set(Some(it.x)),
                y: Set(Some(it.y)),
                z: Set(Some(it.z)),
                drop_time: Set(it.drop_time_ms),
                equipable: Set(Some(i32::from(it.equipable))),
            })
            .exec(&tx)
            .await,
        );
    }
    warn_err(tx.commit().await);
}
