//! World-state reads: NPC respawns, grand bosses, ground items, global
//! variables, and the object-id watermark.

use super::super::GroundItemRow;
use super::warn_err;
use entities::entity;

use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryOrder, QuerySelect, TransactionTrait};
use tracing::{error, warn};

/// One `npc_respawns` row — a raid boss's persisted state.
#[derive(Debug, Clone, Copy)]
pub struct NpcRespawnRow {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// Absolute unix millis the boss is due back, or 0 when it's alive (Java
    /// stores 0 for a living boss and the due time for a dead one).
    pub respawn_time: i64,
    pub cur_hp: f64,
    pub cur_mp: f64,
}
/// Boot load of the whole `npc_respawns` table (Java `DBSpawnManager.load`).
/// Missing table → empty, like the other boot loads.
///
/// A failure here is **logged**, not swallowed: an empty result is
/// indistinguishable from a world with no raid bosses in it, and a boot that
/// quietly leaves every boss unspawned is the shape of GitHub #19.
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
/// Boot load of `character_instance_time` (Java
/// `InstanceManager.restoreInstanceTimes`): `(charId, instanceId, time)`,
/// passed penalties included; the game thread drops those.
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

/// Java's `IdManager` hands out ids from a single pool shared by every
/// world-object type, so the next free id must clear the high-water mark of
/// every table that stores one — not just `characters` (a fresh id here that
/// collides with an existing `items.object_id` fails its INSERT silently).
///
/// The tables are Java's `EXTRACT_USED_OBJECT_ID_QUERIES`: characters, items,
/// clans, ground items and mail. A clan, a dropped item or a message can hold
/// the highest id ever handed out (an item dropped on the ground leaves
/// `items` for `itemsonground`), and counting past characters and items only
/// would give the next character the id of a clan whose warehouse rows share
/// `items.owner_id`, or a new item the id of one still lying on the ground.
///
/// Every id column is `INTEGER`, so their `MAX` decodes as `i32` — PostgreSQL
/// refuses it as `i64`. A failure is logged loudly rather than read as "no
/// rows": counting from `FirstObjectId` again would hand out ids that existing
/// characters and items already hold.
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
/// `GrandBossManager.init` — every `grandboss_data` row.
///
/// A failure here is **logged**, not swallowed. This whole `SELECT` used to
/// fail on a single row whose `currentHP` had been stored as an INTEGER (see
/// `m20260908_000001_grandboss_real_hp`), and the empty result that came back
/// read as "this world has no grand bosses": no Queen Ant, no Orfen, nothing
/// to respawn, and not a word in the log (GitHub #19).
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
/// `CastleManager.load`: every `castle` row (id/name/side).
/// `AirShipManager.load` — every licence and its fuel.
pub(crate) async fn load_air_ships(db: &DatabaseConnection) -> Vec<(i32, i32)> {
    entity::airships::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.owner_id, r.fuel))
        .collect()
}
/// `GlobalVariablesManager.restoreMe` — the whole `global_variables` table.
pub(crate) async fn load_global_variables(db: &DatabaseConnection) -> Vec<(String, String)> {
    entity::global_variables::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.var, r.value.unwrap_or_default()))
        .collect()
}
/// `AnnouncementsTable.load()`'s `SELECT * FROM announcements`, by id.
pub(crate) async fn load_announcements(
    db: &DatabaseConnection,
) -> Vec<(i32, i32, i64, i64, i32, String, String)> {
    entity::announcements::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            (
                r.id, r.r#type, r.initial, r.delay, r.repeat, r.author, r.content,
            )
        })
        .collect()
}
/// `UndergroundColiseumManager.restoreBestTeams`.
pub(crate) async fn load_underground_coliseum(db: &DatabaseConnection) -> Vec<(i32, String, i32)> {
    entity::underground_coliseum::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.arena_id, r.leader, r.wins))
        .collect()
}
/// `ItemsOnGroundManager.load()`'s `SELECT` — every persisted ground item.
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
/// `ItemsOnGroundManager.emptyTable()`.
pub(crate) async fn clear_ground_items(db: &DatabaseConnection) {
    warn_err(entity::itemsonground::Entity::delete_many().exec(db).await);
}
/// `ItemsOnGroundManager.run()` — empty, then reinsert the live set. Java does
/// the same thing for the same reason: a ground item has no stable identity to
/// diff against once it has been picked up or decayed.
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
