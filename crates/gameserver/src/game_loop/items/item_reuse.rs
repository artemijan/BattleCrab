//! Item reuse: Java's `Creature._reuseTimeStampsItems`, the `UseItem` reuse
//! gate (`reuseData` / `sendSharedGroupUpdate`) and the
//! `character_item_reuse_save` store/restore.
//!
//! A stamp is keyed by the item's **object id** and carries its shared reuse
//! group, so two quirks come straight from Java:
//!
//! * the item's own lookup (`getItemRemainingReuseTime`) answers -1 for an
//!   object with no stamp, and the group lookup (`getReuseDelayOnGroup`) only
//!   runs for a group above 0;
//! * the restore finds the item **by item id** (inventory first, then the
//!   warehouse) and stamps that object, whatever object id the row named.
//!
//! Only `UseItem` stamps, and only after the handler's `onItemUse` returned
//! true. Equipment goes through the same gate, which is how a ranged weapon's
//! 1500 ms default `reuse_delay` is read — but it is never stamped.
//!
//! Java's restore also sends `ExUseSharedGroupItem` for a restored grouped
//! etc item in the bag. It runs inside `Player.load`, before the client is
//! attached, and `Player.sendPacket` drops a packet with no client — so no
//! packet goes out on login.

use crate::db;
use crate::game_loop::clans::MS_PER_TICK;
use crate::game_loop::helpers;
use crate::model::ItemReuse;
use crate::model::components::skills::ItemReuses;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// The ms left on a stamp: Java `TimeStamp.getRemaining()`, 0 once passed.
fn remaining_of(world: &World, r: &ItemReuse) -> i64 {
    r.until_tick.saturating_sub(world.tick) as i64 * MS_PER_TICK
}

/// Java `getItemRemainingReuseTime(itemObjId)`: -1 with no stamp.
pub(crate) fn item_remaining(world: &World, oid: i32, item_oid: i32) -> i64 {
    world
        .objects
        .get_component::<ItemReuses>(&oid)
        .and_then(|m| m.0.get(&item_oid))
        .map_or(-1, |r| remaining_of(world, r))
}

/// Java `getReuseDelayOnGroup(group)`: the first running stamp of the group,
/// else -1.
fn group_remaining(world: &World, oid: i32, group: i32) -> i64 {
    if group <= 0 {
        return -1;
    }
    world
        .objects
        .get_component::<ItemReuses>(&oid)
        .and_then(|m| {
            m.0.values()
                .find(|r| r.group == group && r.until_tick > world.tick)
        })
        .map_or(-1, |r| remaining_of(world, r))
}

/// Java `addTimeStampItem(item, reuse)`: a fresh stamp `reuse` ms from now.
pub(crate) fn add_stamp(world: &mut World, oid: i32, item_oid: i32, item_id: i32, reuse_ms: i32) {
    let group = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.shared_reuse_group);
    let until_tick = world.tick + crate::scheduler::ms_to_ticks(reuse_ms);
    insert(
        world,
        oid,
        item_oid,
        ItemReuse {
            item_id,
            group,
            total_ms: reuse_ms,
            until_tick,
        },
    );
}

fn insert(world: &mut World, oid: i32, item_oid: i32, stamp: ItemReuse) {
    if let Some(m) = world.objects.get_component_mut::<ItemReuses>(&oid) {
        m.0.insert(item_oid, stamp);
    } else {
        let mut m = ItemReuses::default();
        m.0.insert(item_oid, stamp);
        world.objects.add_components(&oid, m);
    }
}

/// `UseItem.sendSharedGroupUpdate`: the gauge, only for a group above 0.
pub(crate) fn send_shared_group_update(
    world: &World,
    client_id: u32,
    item_id: i32,
    group: i32,
    remaining_ms: i64,
    total_ms: i32,
) {
    if group > 0 {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::ex_use_shared_group_item(item_id, group, remaining_ms, total_ms),
        );
    }
}

/// `UseItem.reuseData`: the "available again in" line. Java splits the hours
/// and minutes off the ms and takes the seconds from `(ms / 1000) % 60`.
fn reuse_data(world: &World, client_id: u32, item_id: i32, remaining_ms: i64) {
    let hours = (remaining_ms / 3_600_000) as i32;
    let minutes = ((remaining_ms % 3_600_000) as i32) / 60_000;
    let seconds = ((remaining_ms / 1000) % 60) as i32;
    let item = SmParam::ItemName(item_id);
    let (id, params) = if hours > 0 {
        (
            sm_ids::S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_H_S3_MIN_S4_SEC,
            vec![
                item,
                SmParam::Int(hours),
                SmParam::Int(minutes),
                SmParam::Int(seconds),
            ],
        )
    } else if minutes > 0 {
        (
            sm_ids::S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_MIN_S3_SEC,
            vec![item, SmParam::Int(minutes), SmParam::Int(seconds)],
        )
    } else {
        (
            sm_ids::S1_WILL_BE_AVAILABLE_AGAIN_IN_S2_SEC,
            vec![item, SmParam::Int(seconds)],
        )
    };
    helpers::send_sm_to_client(world, client_id, id, &params);
}

/// `UseItem.runImpl`'s reuse gate, for an item whose template reuse is above
/// 0: the item's own stamp first, then its group's. Returns true when the use
/// is refused (the message and the gauge are already sent).
pub(crate) fn blocks_use(world: &World, client_id: u32, oid: i32, item_oid: i32) -> bool {
    let Some(item_id) = crate::game_loop::character::inventory::item_id_of(world, oid, item_oid)
    else {
        return false;
    };
    let Some((reuse_delay, group)) = world
        .data
        .item_data
        .get(item_id)
        .map(|t| (t.reuse_delay, t.shared_reuse_group))
    else {
        return false;
    };
    if reuse_delay <= 0 {
        return false;
    }
    let own = item_remaining(world, oid, item_oid);
    if own > 0 {
        reuse_data(world, client_id, item_id, own);
        send_shared_group_update(world, client_id, item_id, group, own, reuse_delay);
        return true;
    }
    let on_group = group_remaining(world, oid, group);
    if on_group > 0 {
        reuse_data(world, client_id, item_id, on_group);
        send_shared_group_update(world, client_id, item_id, group, on_group, reuse_delay);
        return true;
    }
    false
}

/// `storeItemReuseDelay`: every stamp still running, as an absolute
/// wall-clock end.
pub(crate) fn rows_to_save(world: &World, reuses: Option<&ItemReuses>) -> Vec<db::ItemReuseRow> {
    let Some(reuses) = reuses else {
        return Vec::new();
    };
    let now_ms = commons::util::now_millis();
    reuses
        .0
        .iter()
        .filter(|(_, r)| r.until_tick > world.tick)
        .map(|(&item_obj_id, r)| db::ItemReuseRow {
            item_id: r.item_id,
            item_obj_id,
            reuse_delay: r.total_ms,
            systime_ms: now_ms + remaining_of(world, r),
        })
        .collect()
}

/// `restoreItemReuse`: each row whose item id is in the bag (else the
/// warehouse) with a template reuse above 0 and more than 10 ms left.
pub(crate) fn restore(
    data: &crate::data::GameData,
    bundle: &mut crate::model::PlayerData,
    rows: &[db::ItemReuseRow],
    now_tick: u64,
    now_ms: i64,
) {
    for row in rows {
        let item_oid = bundle
            .inventory
            .first_of_item(row.item_id)
            .or_else(|| bundle.warehouse.0.first_of_item(row.item_id))
            .map(|i| i.object_id);
        let Some(item_oid) = item_oid else {
            continue;
        };
        let Some(group) = data
            .item_data
            .get(row.item_id)
            .filter(|t| t.reuse_delay > 0)
            .map(|t| t.shared_reuse_group)
        else {
            continue;
        };
        let remaining = row.systime_ms - now_ms;
        if remaining > 10 {
            bundle.item_reuses.0.insert(
                item_oid,
                ItemReuse {
                    item_id: row.item_id,
                    group,
                    total_ms: row.reuse_delay,
                    until_tick: now_tick + crate::scheduler::ms_to_ticks(remaining),
                },
            );
        }
    }
}
