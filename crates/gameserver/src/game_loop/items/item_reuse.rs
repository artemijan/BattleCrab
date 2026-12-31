//! An item's own reuse (Java `Creature._reuseTimeStampsItems`): the stamp
//! `UseItem` sets after a successful use, the shared-group lookup, and the
//! messages and `ExUseSharedGroupItem` that go with them. The skills an item
//! casts keep their own reuse besides (`skills::cast::reuse`).

use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::{ItemReuse, ItemReuses};
use network::server_packets::{self as sp, SmParam, sm_ids};

fn remaining(world: &World, stamp: &ItemReuse) -> i64 {
    stamp.until_tick.saturating_sub(world.tick).to_i64() * 100
}

/// Java `getItemRemainingReuseTime(itemObjId)`: ms left, 0 when none.
pub(crate) fn remaining_ms(world: &World, owner: i32, item_object_id: i32) -> i64 {
    world
        .objects
        .get_component::<ItemReuses>(&owner)
        .and_then(|r| r.0.get(&item_object_id))
        .map_or(0, |s| remaining(world, s))
}

/// The reuse delay of an item that may be used again, 0 for one without;
/// `None` while it cools down.
pub(crate) fn ready_with(
    world: &World,
    owner: i32,
    item_object_id: i32,
    item_id: i32,
) -> Option<i32> {
    let template = world.data.item_data.get(item_id);
    let reuse = template.map_or(0, |t| t.reuse_delay);
    (reuse <= 0 || remaining_ms(world, owner, item_object_id) <= 0).then_some(reuse)
}

/// Java `getReuseDelayOnGroup(group)`: ms left on any stamp of the group, 0
/// when none (or `group` is 0).
pub(crate) fn group_remaining_ms(world: &World, owner: i32, group: i32) -> i64 {
    if group <= 0 {
        return 0;
    }
    world
        .objects
        .get_component::<ItemReuses>(&owner)
        .and_then(|r| {
            r.0.values()
                .filter(|s| s.group == group)
                .map(|s| remaining(world, s))
                .find(|ms| *ms > 0)
        })
        .unwrap_or(0)
}

/// Java `addTimeStampItem(item, reuse)`, or with `remaining_ms` for a
/// restored stamp (`addTimeStampItem(item, reuse, systime)`).
pub(crate) fn stamp(
    world: &mut World,
    owner: i32,
    item_object_id: i32,
    item_id: i32,
    total_ms: i32,
    remaining_ms: i64,
) {
    let group = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.shared_reuse_group);
    let entry = ItemReuse {
        item_id,
        until_tick: world.tick + data::model::ticks::ms_to_ticks(remaining_ms),
        total_ms,
        group,
    };
    if let Some(r) = world.objects.get_component_mut::<ItemReuses>(&owner) {
        r.0.insert(item_object_id, entry);
    } else {
        let mut r = ItemReuses::default();
        r.0.insert(item_object_id, entry);
        world.objects.add_components(&owner, r);
    }
}

/// `UseItem.reuseData` and `ItemSkillsTemplate.checkReuse`'s message: a name
/// and the time left, in hours, minutes or seconds. The name is the item's,
/// except for `checkReuse` on a non-static item skill, which names the skill.
pub(crate) fn send_remaining_message(
    world: &World,
    client_id: u32,
    name: SmParam,
    remaining_ms: i64,
) {
    let hours = (remaining_ms / 3_600_000).to_i32();
    let minutes = ((remaining_ms % 3_600_000) / 60_000).to_i32();
    let seconds = ((remaining_ms / 1000) % 60).to_i32();
    let (id, params) = if hours > 0 {
        (
            sm_ids::THERE_ARE_S2_HR_S3_MIN_AND_S4_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
            vec![
                name,
                SmParam::Int(hours),
                SmParam::Int(minutes),
                SmParam::Int(seconds),
            ],
        )
    } else if minutes > 0 {
        (
            sm_ids::THERE_ARE_S2_MIN_S3_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
            vec![name, SmParam::Int(minutes), SmParam::Int(seconds)],
        )
    } else {
        (
            sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
            vec![name, SmParam::Int(seconds)],
        )
    };
    crate::game_loop::helpers::send_sm_to_client(world, client_id, id, &params);
}

/// `UseItem.sendSharedGroupUpdate`: only for an item in a group.
pub(crate) fn send_shared_group_update(
    world: &World,
    client_id: u32,
    item_id: i32,
    group: i32,
    remaining_ms: i64,
    total_ms: i32,
) {
    if group > 0 {
        crate::game_loop::helpers::send_to_client(
            world,
            client_id,
            sp::ex_use_shared_group_item(item_id, group, remaining_ms, total_ms),
        );
    }
}

/// `UseItem`'s reuse gate: the item's own stamp, then its group's. Answers
/// the player and returns `true` when the item is still cooling down.
pub(crate) fn refuses_use(
    world: &World,
    client_id: u32,
    owner: i32,
    item_object_id: i32,
    item_id: i32,
) -> bool {
    let Some(t) = world.data.item_data.get(item_id) else {
        return false;
    };
    if t.reuse_delay <= 0 {
        return false;
    }
    let (reuse, group) = (t.reuse_delay, t.shared_reuse_group);
    let left = remaining_ms(world, owner, item_object_id);
    let left = if left > 0 {
        left
    } else {
        group_remaining_ms(world, owner, group)
    };
    if left <= 0 {
        return false;
    }
    send_remaining_message(world, client_id, SmParam::ItemName(item_id), left);
    send_shared_group_update(world, client_id, item_id, group, left, reuse);
    true
}

/// `UseItem` after a handler answered `true`: stamp the item and tell the
/// client about its group.
pub(crate) fn on_used(
    world: &mut World,
    client_id: u32,
    owner: i32,
    item_object_id: i32,
    item_id: i32,
) {
    let Some((reuse, group)) = world
        .data
        .item_data
        .get(item_id)
        .map(|t| (t.reuse_delay, t.shared_reuse_group))
    else {
        return;
    };
    if reuse <= 0 {
        return;
    }
    stamp(
        world,
        owner,
        item_object_id,
        item_id,
        reuse,
        i64::from(reuse),
    );
    send_shared_group_update(world, client_id, item_id, group, i64::from(reuse), reuse);
}

/// Fixed (F135): `restoreItemReuse` sends an `ExUseSharedGroupItem` for each
/// restored etc item in the inventory with a group, but it runs before the
/// client is attached, so Java's packets go nowhere and the client shows no
/// group cooldown after a relog. The port sends them at enter-world.
pub(crate) fn send_restored_groups(world: &World, client_id: u32, player: i32) {
    let Some(reuses) = world.objects.get_component::<ItemReuses>(&player) else {
        return;
    };
    let Some(inv) = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player)
    else {
        return;
    };
    for (item_oid, s) in &reuses.0 {
        let left = remaining(world, s);
        if s.group <= 0 || left <= 0 || inv.by_object_id(*item_oid).is_none() {
            continue;
        }
        let etc = world
            .data
            .item_data
            .get(s.item_id)
            .is_some_and(|t| t.kind == data::item_data::kinds::ItemKind::Etc);
        if etc {
            send_shared_group_update(world, client_id, s.item_id, s.group, left, s.total_ms);
        }
    }
}
