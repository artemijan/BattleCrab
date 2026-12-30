//! Ground items (`ItemsOnGroundManager`): items lying in the world as entities
//! with [`GroundItem`]/[`Position`]/[`RegionCell`], indexed in
//! `World::ground_item_regions`. Created by a player drop (`RequestDropItem`) or
//! monster death with auto-loot off, made visible to players entering the
//! region (`SpawnItem`, via `visibility`), and picked up by a click (`Action` →
//! [`pickup_ground_item`]).

use super::cursed_weapon;
use crate::game_loop::character::{inventory, sit_stand};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::moderation::punishment;
use crate::game_loop::net::broadcast;
use crate::game_loop::party::command_channel;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use crate::game_loop::{items, quests};
use data::item_data::kinds::ActionType;
use data::model::components::commerce::GroundItem;
use data::model::components::space::{InstanceId, Position, RegionCell};
use data::model::inventory::Inventory;
use data::model::region::region_of;
use network::client_packets as cp;
use network::server_packets::{self, GroundItemView};

/// `ItemTemplate.TYPE2_QUEST` — the `type2` value quest-typed templates carry.
const TYPE2_QUEST: i32 = 3;

/// `RequestDropItem`'s `isInsideRadius2D(_x, _y, 0, 150)` — how far from the
/// player the client may ask for the item to land, in 2D.
const DROP_RADIUS: i64 = 150;

/// `RequestDropItem`'s `Math.abs(_z - player.getZ()) > 50` — the vertical
/// tolerance on that same request, so a drop can't be aimed off a ledge.
const DROP_MAX_Z_DIFF: i32 = 50;

/// `ItemData.createItem("loot")`'s ordinary drop protection: 15 s (150 ticks)
/// during which only the killer and their party may pick the stack up.
///
/// Raid drops use `RaidLootRightsInterval` instead — a config value, and a
/// different owner (the privileged command channel's leader) — so they pass
/// their own window to [`reserve_for`] rather than this.
pub(crate) const LOOT_PROTECTION_TICKS: u64 = 150;

/// Reserve a freshly dropped stack for `owner_oid` for `ticks`.
///
/// A no-op when `owner_oid` is 0 — Java's "owned by nobody", which is what a
/// raid drop with no active command-channel claim gets, and which must not be
/// confused with "owned by object 0".
pub(crate) fn reserve_for(world: &mut World, ground_oid: i32, owner_oid: i32, ticks: u64) {
    if owner_oid == 0 {
        return;
    }
    let until = world.tick + ticks;
    if let Some(g) = world.objects.get_component_mut::<GroundItem>(&ground_oid) {
        g.owner_id = owner_oid;
        g.owner_until_tick = until;
    }
}

/// Java `DropProtection.PROTECTED_MILLIS_TIME`: 15 s (150 ticks).
pub(crate) const DROP_PROTECTION_TICKS: u64 = 150;

/// `DropProtection.protect(creature)`: for [`DROP_PROTECTION_TICKS`] only
/// `creature` and its party may pick the stack up. A no-op for 0 (Java only
/// protects for a non-null creature).
pub(crate) fn protect(world: &mut World, ground_oid: i32, creature_oid: i32) {
    if creature_oid == 0 {
        return;
    }
    let until = world.tick + DROP_PROTECTION_TICKS;
    if let Some(g) = world.objects.get_component_mut::<GroundItem>(&ground_oid) {
        g.protect_owner = creature_oid;
        g.protect_until_tick = until;
    }
}

/// `DropProtection.tryPickUp(actor)`: unprotected, the owner, or a member of
/// the owner's party. Expiry (`run`) is lazy.
pub(crate) fn drop_protection_allows(world: &World, g: &GroundItem, actor_oid: i32) -> bool {
    if g.protect_owner == 0 || world.tick >= g.protect_until_tick || g.protect_owner == actor_oid {
        return true;
    }
    let party_of = |oid: i32| {
        world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&oid)
            .map(|r| r.0)
    };
    party_of(g.protect_owner).is_some_and(|p| party_of(actor_oid) == Some(p))
}

/// `Npc.dropItem(creature, …)`'s two locks on a fresh drop, in Java's order:
///
/// 1. `ItemManager.createItem(LOOT, itemId, count, creature, npc)` sets
///    `ownerId` unless the item is on `AutoLootItemIds`: a raid's drop goes to
///    the privileged command channel's leader for `RaidLootRightsInterval`
///    (only with `AutoLootRaids` off, and nobody without a claim); any other
///    drop to `creature` for 15 s, but only with `AutoLoot` off.
/// 2. `getDropProtection().protect(creature)` — always.
///
/// Round 17: the port used to give every drop one CC-aware owner, so a
/// command-channel member outside the killer's party looted at once.
pub(crate) fn lock_npc_drop(world: &mut World, ground_oid: i32, npc_oid: i32, creature_oid: i32) {
    if creature_oid == 0 {
        return;
    }
    let Some(item_id) = world
        .objects
        .get_component::<GroundItem>(&ground_oid)
        .map(|g| g.item_id)
    else {
        return;
    };
    let cfg = &world.cfg.character;
    if !cfg.auto_loot_item_ids.contains(&item_id) {
        if crate::game_loop::npc::bosses::raid_curse::gives_raid_curse(world, npc_oid) {
            if !cfg.auto_loot_raids
                && let Some(leader) =
                    crate::game_loop::party::command_channel::loot_rights_cc(world, npc_oid)
                        .and_then(|cc| world.command_channels.get(&cc))
                        .map(|cc| cc.leader)
            {
                let ticks = cfg.raid_loot_rights_interval * 10;
                reserve_for(world, ground_oid, leader, ticks);
            }
        } else if !cfg.auto_loot {
            reserve_for(world, ground_oid, creature_oid, LOOT_PROTECTION_TICKS);
        }
    }
    protect(world, ground_oid, creature_oid);
}

/// Who dropped a ground item — Java gates auto-destroy differently for the two
/// (`Player.dropItem` vs `Npc.dropItem`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DropSource {
    /// A player's `RequestDropItem`: only auto-destroyed when
    /// `DestroyPlayerDroppedItem` is set (+ the equipable sub-gate).
    Player,
    /// An NPC death drop with auto-loot off: auto-destroyed whenever
    /// `AutoDestroyDroppedItemAfter > 0`.
    Npc,
    /// A cursed weapon dropped by a slain monster: Java calls
    /// `_item.setDropTime(0)` to exempt it from `ItemsAutoDestroy` — the
    /// `CursedWeapon` remove-task owns its lifetime instead.
    CursedWeapon,
}

/// The auto-destroy delay (seconds) for a freshly dropped item, or `None` when
/// it should never be scheduled — the port of the `ItemsAutoDestroyTaskManager.
/// addItem` gates in `Player.dropItem` / `Npc.dropItem`, followed by the
/// delay the manager's own `run` picks.
///
/// **The gate differs by caller.** `Npc.dropItem` (and the ground-item reload)
/// test `((AUTODESTROY_ITEM_AFTER > 0) && !hasExImmediateEffect()) ||
/// ((HERB_AUTO_DESTROY_TIME > 0) && hasExImmediateEffect())` — an *either/or*,
/// so a herb is scheduled off `AutoDestroyHerbTime` (60 s) whether or not the
/// ordinary destroyer is on. Both `Player.dropItem` overloads instead test
/// `AUTODESTROY_ITEM_AFTER > 0 && DESTROY_DROPPED_PLAYER_ITEM` plus the
/// equipable sub-gate, with no herb arm at all.
///
/// **The delay does not.** `run` takes the template's `auto_destroy_time`
/// when it is set, else the herb delay for a herb, else the ordinary one.
fn auto_destroy_delay(world: &World, item_id: i32, source: DropSource) -> Option<u64> {
    let g = &world.cfg.general;
    if g.protected_items.contains(&item_id) {
        return None;
    }
    let template = world.data.item_data.get(item_id);
    // `hasExImmediateEffect()` — the herb flag.
    let herb = template.is_some_and(|t| t.ex_immediate_effect);
    let scheduled = match source {
        DropSource::CursedWeapon => false,
        DropSource::Npc => {
            if herb {
                g.herb_auto_destroy_time > 0
            } else {
                g.autodestroy_item_after > 0
            }
        }
        DropSource::Player => {
            let equipable = template.is_some_and(|t| t.is_equipable());
            g.autodestroy_item_after > 0
                && g.destroy_dropped_player_item
                && (!equipable || g.destroy_equipable_player_item)
        }
    };
    if !scheduled {
        return None;
    }
    // `run`'s choice: the template's `auto_destroy_time` (whole seconds on the
    // dist), else the herb delay for a herb, else the ordinary one.
    Some(world.data.item_data.auto_destroy_ms(item_id).map_or(
        if herb {
            g.herb_auto_destroy_time
        } else {
            g.autodestroy_item_after
        },
        |ms| ms as u64 / 1000,
    ))
}

/// `Item.isProtected()` for a fresh drop, as `ItemsOnGroundManager.save`
/// reads it (-1 for the drop time). Only `Player.dropItem` protects: with
/// `DestroyPlayerDroppedItem` an equipable item unless
/// `DestroyEquipableItem`, without it every item. An NPC's drop
/// (`setProtected(false)`) and any other drop keep their real stamp. A cursed
/// weapon is never saved to the ground table, and stays -1.
fn is_protected_drop(world: &World, item_id: i32, source: DropSource) -> bool {
    let g = &world.cfg.general;
    match source {
        DropSource::CursedWeapon => true,
        DropSource::Npc => false,
        DropSource::Player => {
            if g.destroy_dropped_player_item {
                world
                    .data
                    .item_data
                    .get(item_id)
                    .is_some_and(|t| t.is_equipable())
                    && !g.destroy_equipable_player_item
            } else {
                true
            }
        }
    }
}

/// Build a ground item's wire view (display id = item id — no disguised items;
/// stackable from the template).
pub(crate) fn ground_item_view(world: &World, oid: i32) -> Option<GroundItemView> {
    let g = world.objects.get_component::<GroundItem>(&oid)?;
    let pos = world.objects.get_component::<Position>(&oid)?;
    let stackable = world
        .data
        .item_data
        .get(g.item_id)
        .map(|t| t.is_stackable)
        .unwrap_or(false);
    Some(GroundItemView {
        object_id: g.object_id,
        display_id: g.item_id,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        stackable,
        count: g.count,
        enchant: g.enchant,
        augmented: g.carried.is_some_and(|c| c.is_augmented()),
        special_abilities: g.carried.map_or(0, |c| {
            c.ensoul_options.iter().filter(|&&id| id != 0).count() as u8
        }),
    })
}

/// Drop an item into the world at `(x, y, z)` and broadcast the toss animation
/// (`DropItem` from `dropper_oid`). Returns the ground item's object id.
pub(crate) fn spawn_ground_item(
    world: &mut World,
    item_id: i32,
    count: i64,
    enchant: i32,
    x: i32,
    y: i32,
    z: i32,
    dropper_oid: i32,
    source: DropSource,
) -> i32 {
    spawn_ground_item_carrying(
        world,
        item_id,
        count,
        enchant,
        (x, y, z),
        dropper_oid,
        source,
        None,
    )
}

/// As [`spawn_ground_item`], for a player's own item that keeps what it
/// carries (augmentation, soul crystals, …). It is on the ground item before
/// the toss is broadcast, so `DropItem` writes it as Java does.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_ground_item_carrying(
    world: &mut World,
    item_id: i32,
    count: i64,
    enchant: i32,
    (x, y, z): (i32, i32, i32),
    dropper_oid: i32,
    source: DropSource,
    carried: Option<data::model::inventory::ItemInstance>,
) -> i32 {
    // `Item.dropMe(dropper, x, y, z)`: with a dropper the spot goes through
    // `GeoEngine.getValidLocation` from the dropper's position, so an item
    // never lands past a wall or a closed door; with none it lies as asked.
    let (x, y, z) = match maybe_position(world, dropper_oid).filter(|_| dropper_oid != 0) {
        Some(from) => world
            .geo_of(dropper_oid)
            .get_valid_location(from.x, from.y, from.z, x, y, z),
        None => (x, y, z),
    };
    let object_id = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    // Until the dropper is saved their stored rows still hold the item.
    if world
        .objects
        .has_component::<data::model::Player>(&dropper_oid)
    {
        world.unsaved_moves.link(dropper_oid, object_id);
    }
    let region = region_of(x, y, z);
    world.ground_item_regions.insert(region, object_id);
    world.objects.spawn(
        object_id,
        (
            GroundItem {
                object_id,
                item_id,
                count,
                enchant,
                owner_id: 0,
                owner_until_tick: 0,
                protect_owner: 0,
                protect_until_tick: 0,
                // `dropMe` stamps `System.currentTimeMillis()`; the stored
                // stamp is -1 only for an item `isProtected()`.
                drop_time_ms: if is_protected_drop(world, item_id, source) {
                    -1
                } else {
                    commons::util::now_millis()
                },
                carried,
            },
            Position {
                x,
                y,
                z,
                heading: 0,
            },
            RegionCell(region),
        ),
    );
    // `Item.dropMe`: it lies in its dropper's instance.
    let instance = instance_of(world, dropper_oid);
    if instance != 0 {
        world
            .objects
            .add_components(&object_id, InstanceId(instance));
    }
    if let Some(view) = ground_item_view(world, object_id) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            instance,
            &server_packets::drop_item(dropper_oid, &view),
        );
    }
    // Auto-destroy scheduling, gated by General.ini: a player's drop persists
    // unless `DestroyPlayerDroppedItem` is set (dist default: off), while an NPC
    // drop decays after `AutoDestroyDroppedItemAfter`.
    if let Some(delay_secs) = auto_destroy_delay(world, item_id, source) {
        world.scheduler.schedule(
            autodestroy_sweep_tick(world.tick + delay_secs * 10),
            ScheduledTask::GroundItemDecay {
                item_object_id: object_id,
            },
        );
    }
    object_id
}

/// `ItemsAutoDestroyTaskManager` sweeps every 5 s from boot
/// (`scheduleAtFixedRate(this, 5000, 5000)`) and decays an item once its
/// delay is strictly past, so a decay due at `due` happens at the next beat.
fn autodestroy_sweep_tick(due: u64) -> u64 {
    crate::game_loop::scheduler::next_sweep_tick(due, 50, 50)
}

/// `Npc.RANDOM_ITEM_DROP_LIMIT` — how far from the corpse, per axis, a drop
/// may land.
const RANDOM_ITEM_DROP_LIMIT: i32 = 70;

/// `Npc.dropItem(creature, itemId, itemCount)`: a monster's drop put on the
/// ground, locked for `creature_oid` by [`lock_npc_drop`].
///
/// Each object lands at its own random spot within
/// [`RANDOM_ITEM_DROP_LIMIT`] of the NPC on x and y, 20 above it, and
/// `Item.dropMe` pulls that back to the last walkable cell on the way there.
/// A stackable drop is one object holding the whole count; a non-stackable one
/// is `itemCount` objects of one each — or a single one when `MultipleItemDrop`
/// is off, the rest being lost, as in Java's loop.
pub(crate) fn drop_item_from_npc(
    world: &mut World,
    npc_oid: i32,
    item_id: i32,
    count: i64,
    creature_oid: i32,
) -> Option<i32> {
    let pos = maybe_position(world, npc_oid)?;
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let (objects, per_object) = if stackable {
        (1, count)
    } else if world.cfg.general.multiple_item_drop {
        (count.max(1), 1)
    } else {
        (1, 1)
    };
    let mut last = None;
    for _ in 0..objects {
        let (x, y, z) = npc_drop_spot(world, &pos);
        let ground_oid = spawn_ground_item(
            world,
            item_id,
            per_object,
            0,
            x,
            y,
            z,
            npc_oid,
            DropSource::Npc,
        );
        lock_npc_drop(world, ground_oid, npc_oid, creature_oid);
        last = Some(ground_oid);
    }
    // `Npc.dropItem` returns the last item it dropped.
    last
}

/// `Npc.dropItem`'s landing spot: a random point within
/// [`RANDOM_ITEM_DROP_LIMIT`] of the NPC at `pos` on x and y, 20 above it.
/// [`spawn_ground_item`] then pulls it back to the last walkable cell on the
/// way from the NPC (`Item.dropMe`).
pub(crate) fn npc_drop_spot(world: &mut World, pos: &Position) -> (i32, i32, i32) {
    let x = pos.x + world.roll(RANDOM_ITEM_DROP_LIMIT * 2 + 1) - RANDOM_ITEM_DROP_LIMIT;
    let y = pos.y + world.roll(RANDOM_ITEM_DROP_LIMIT * 2 + 1) - RANDOM_ITEM_DROP_LIMIT;
    (x, y, pos.z + 20)
}

/// The landing half of `Player.dropItem(process, item, reference, …)` — the
/// overload a death drop goes through, which picks the spot itself: within 25
/// of the player on x and y (`getX() + Rnd.get(50) - 25`), 20 above, then
/// `Item.dropMe`'s walk back to the last walkable cell. Returns the ground
/// item's object id; taking the item out of the inventory is the caller's.
/// `source` picks the auto-destroy rule (a wielder's cursed weapon never
/// decays).
pub(crate) fn drop_item_from_player(
    world: &mut World,
    player_oid: i32,
    item_id: i32,
    count: i64,
    enchant: i32,
    source: DropSource,
    carried: Option<data::model::inventory::ItemInstance>,
) -> Option<i32> {
    let pos = maybe_position(world, player_oid)?;
    let x = pos.x + world.roll(50) - 25;
    let y = pos.y + world.roll(50) - 25;
    let z = pos.z + 20;
    Some(spawn_ground_item_carrying(
        world,
        item_id,
        count,
        enchant,
        (x, y, z),
        player_oid,
        source,
        carried,
    ))
}

/// `ItemsOnGroundManager` cleanup task: remove a ground item that has lain past
/// its lifetime (no-op if it was already picked up).
pub(crate) fn handle_ground_item_decay(world: &mut World, item_object_id: i32) {
    let Some(region) = region_cell_of(world, item_object_id) else {
        return;
    };
    if !world.objects.has_component::<GroundItem>(&item_object_id) {
        return;
    }
    despawn_ground_item(world, item_object_id, region);
}

/// Remove a ground item from the world (despawn + drop from the region index +
/// `DeleteObject` to nearby). Java `World.removeVisibleObject`'s sweep first
/// releases every player around the region holding the item as the target
/// (`setTarget(null)`, their `TargetUnselected`), ahead of the `DeleteObject`.
pub(crate) fn despawn_ground_item(
    world: &mut World,
    item_oid: i32,
    region: data::model::region::RegionKey,
) {
    let instance = instance_of(world, item_oid);
    // `removeVisibleObject(this, oldRegion)`: a player around the region
    // walking to pick it up forgets it (`FORGET_OBJECT` → IDLE) before its
    // selection is released; one out of view walks on to its last spot, read
    // here while the item is still there.
    crate::game_loop::combat::players_forget_object(world, item_oid, region);
    world.objects.despawn(&item_oid);
    world.ground_item_regions.remove(&region, item_oid);
    // Its stored row goes before any save of whoever takes it, or the next
    // start would put it back on the ground.
    if let Some(object_id) = world.stored_ground_items.remove(&item_oid) {
        let _ = world.db.send(db::DbCommand::DeleteGroundItem { object_id });
    }
    crate::game_loop::combat::target::release_target_holders_around(world, item_oid, region);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::delete_object(item_oid),
    );
}

/// `looter` takes up `ground_oid`: if the player who dropped it has not been
/// saved since, the two are saved together from now on. The party may share the
/// item out, so its members are tied in as well.
pub(crate) fn link_pickup(world: &mut World, ground_oid: i32, looter: i32) {
    if !world.unsaved_moves.contains(ground_oid) {
        return;
    }
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&looter)
        .and_then(|party| world.parties.get(&party.0))
        .map(|party| party.members.clone())
        .unwrap_or_default();
    world.unsaved_moves.link(ground_oid, looter);
    for member in party {
        world.unsaved_moves.link(ground_oid, member);
    }
}

/// What lies in an instance goes with it.
pub(crate) fn remove_of_instance(world: &mut World, instance_id: i32) {
    let mut items = Vec::new();
    world
        .objects
        .for_each_mut::<(&GroundItem, &InstanceId, &RegionCell)>(|(g, instance, region)| {
            if instance.0 == instance_id {
                items.push((g.object_id, region.0));
            }
        });
    for (item, region) in items {
        despawn_ground_item(world, item, region);
    }
}

/// `Player.doPickupItem`: pick a ground item up into `player_oid`'s inventory —
/// the pickup animation to nearby, remove from the world, and add to inventory
/// with the "you obtained" message + `InventoryUpdate`.
///
/// The **enchant level survives the round trip**. Java gets that for free —
/// drop and pickup move one `Item` instance between containers — while this
/// port mints a fresh instance on the give path, so `GroundItem::enchant` is
/// passed across explicitly. Without it a dropped `+7` weapon came back `+0`.
pub(crate) fn pickup_ground_item(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_oid: i32,
) {
    // `CreatureAI.onIntentionPickUp`'s REST branch. The click path enforces it
    // up front in `combat::start_pickup_intent` (where Java has it); repeating
    // it here covers the callers that reach `doPickupItem` without an
    // intention — auto-play looting — and the case where the player sits down
    // mid-walk. Loot stays on the floor until they stand.
    if sit_stand::is_resting(world, player_oid) {
        send_action_failed(world, client_id);
        return;
    }
    // `getActiveTradeList() != null`: no pickup with a trade window open.
    if world
        .objects
        .has_component::<data::model::components::commerce::Trade>(&player_oid)
    {
        crate::game_loop::helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
            &[],
        );
        return;
    }
    let Some(g) = world
        .objects
        .get_component::<GroundItem>(&item_oid)
        .cloned()
    else {
        return;
    };
    let Some(pos) = maybe_position(world, item_oid) else {
        return;
    };
    let region = region_cell_of(world, item_oid).unwrap_or_else(|| region_of(pos.x, pos.y, pos.z));
    // `getDropProtection().tryPickUp(this)`, ahead of the capacity check.
    if !drop_protection_allows(world, &g, player_oid) {
        send_action_failed(world, client_id);
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
                &[server_packets::SmParam::ItemName(g.item_id)],
            ),
        );
        return;
    }
    let template = world.data.item_data.get(g.item_id);
    let stackable = template.is_some_and(|t| t.is_stackable);
    let herb = template.is_some_and(|t| t.ex_immediate_effect);
    let is_quest = template.is_some_and(|t| t.is_quest_item);
    // `getItemType() instanceof ArmorType || instanceof WeaponType`.
    let gear = template.is_some_and(|t| t.kind != data::item_data::kinds::ItemKind::Etc);
    let party_id = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&player_oid)
        .map(|r| r.0);
    // `((isInParty() && FINDERS_KEEPERS) || !isInParty()) &&
    // !_inventory.validateCapacity(target)`: a full bag refuses the pickup
    // unless a party rule will hand the item to somebody else.
    let finders_keepers = party_id
        .and_then(|pid| world.parties.get(&pid))
        .is_none_or(|p| p.distribution == data::model::party::LootRule::FindersKeepers);
    if finders_keepers && !pickup_fits(world, player_oid, g.item_id, stackable, herb, is_quest) {
        send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOUR_INVENTORY_IS_FULL,
        );
        return;
    }
    // `isInvul() && !isGM()`: "You have failed to pick up $s1."
    if crate::game_loop::combat::damage_message::is_invul(world, player_oid)
        && !crate::game_loop::helpers::is_gm(world, player_oid)
    {
        send_action_failed(world, client_id);
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
                &[server_packets::SmParam::ItemName(g.item_id)],
            ),
        );
        return;
    }
    // `getOwnerId()` (`Player.doPickupItem`, after the invul check): while
    // owned, only the owner, their party, or their command channel may take it.
    if g.owner_id != 0
        && world.tick < g.owner_until_tick
        && g.owner_id != player_oid
        && !command_channel::is_in_looter_party(world, player_oid, g.owner_id)
    {
        use network::server_packets::{SmParam, sm_ids};
        let sm = if g.item_id == data::item_data::ADENA_ID {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1_ADENA,
                &[SmParam::Long(g.count)],
            )
        } else if g.count > 1 {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S2_S1_S,
                &[SmParam::ItemName(g.item_id), SmParam::Long(g.count)],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
                &[SmParam::ItemName(g.item_id)],
            )
        };
        send_action_failed(world, client_id);
        send_to_client(world, client_id, sm);
        return;
    }
    let combat_flag = g.item_id == data::model::fort::COMBAT_FLAG;
    if combat_flag && !crate::game_loop::fort::flags::can_pick_up(world, player_oid) {
        send_action_failed(world, client_id);
        return;
    }
    // `Item.pickupMe`: "Prevent dropping and picking up items while using
    // MaintainEnchantment multisells" — picking anything up closes such a
    // window (`setMultiSell(null)`), so its prepared rows cannot be exchanged.
    let maintain_enchantment = world
        .objects
        .get_component::<data::model::components::commerce::ActiveMultisell>(&player_oid)
        .and_then(|active| world.data.multisells.get(active.list_id))
        .is_some_and(|list| list.maintain_enchantment);
    if maintain_enchantment {
        world
            .objects
            .remove_component::<data::model::components::commerce::ActiveMultisell>(&player_oid);
    }
    link_pickup(world, item_oid, player_oid);
    // A cursed weapon lying on the ground curses whoever grabs it — route into
    // the cursed-weapon pickup path (its own get-item broadcast + despawn +
    // activation) instead of the plain give. Java reaches it through
    // `addItem` after every pickup gate above (loot protection, a full bag,
    // invulnerability); the port checked it first (round 17).
    if cursed_weapon::is_dropped_cursed(world, g.item_id) {
        cursed_weapon::try_pickup(
            world, client_id, player_oid, item_oid, region, g.item_id, pos,
        );
        return;
    }
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance_of(world, item_oid),
        &server_packets::get_item(player_oid, item_oid, pos.x, pos.y, pos.z),
    );
    despawn_ground_item(world, item_oid, region);
    let src = g.carried.unwrap_or_else(|| {
        data::model::inventory::ItemInstance::detached(0, g.item_id, g.count, g.enchant)
    });
    // "Auto use herbs - pick up": the item's handler runs on the spot and the
    // herb is destroyed whatever it answered; it never reaches the bag.
    if herb {
        use_picked_up_herb(world, player_oid, item_oid, &src, g.count);
        quests::notify_item_pickup(world, client_id, player_oid, g.item_id);
        return;
    }
    // "if item is instance of ArmorType or WeaponType broadcast an
    // "Attention" system message" — to the picker too (`broadcastPacket`).
    // Not for a combat flag, which takes its own branch in Java.
    if gear && !combat_flag {
        let name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
        let sm = if src.enchant_level > 0 {
            server_packets::system_message_with(
                server_packets::sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2_S3,
                &[
                    server_packets::SmParam::PlayerName(name),
                    server_packets::SmParam::Int(src.enchant_level),
                    server_packets::SmParam::ItemName(g.item_id),
                ],
            )
        } else {
            server_packets::system_message_with(
                server_packets::sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2,
                &[
                    server_packets::SmParam::PlayerName(name),
                    server_packets::SmParam::ItemName(g.item_id),
                ],
            )
        };
        broadcast::broadcast_including_self(world, player_oid, &sm);
    }
    // "Check if a Party is in progress": `_party.distributeItem(this, target)`.
    // A combat flag stays with whoever took it, ahead of the party branch in
    // Java (herbs and cursed weapons left above).
    let picker_at = maybe_position(world, player_oid).map(|p| (p.x, p.y));
    match (party_id, picker_at) {
        (Some(party_id), Some(picker_at)) if !herb && !combat_flag => {
            if g.item_id == data::item_data::ADENA_ID {
                // `distributeAdena(player, item.getCount(), player)`: split
                // between the members in range of the picker.
                crate::game_loop::party::distribute_item(
                    world, party_id, player_oid, g.item_id, g.count, picker_at,
                );
            } else {
                // `getActualLooter(player, item.getId(), false, player)`: the
                // loot rule names who gets it, measured from the picker. A
                // looter with no session falls back to the picker.
                let picked = crate::game_loop::party::spoil_looter(
                    world, player_oid, g.item_id, false, picker_at,
                );
                let (looter, looter_client) =
                    match crate::game_loop::helpers::client_for_player(world, picked) {
                        Some(client) => (picked, client),
                        None => (player_oid, client_id),
                    };
                // `target.addItem(LOOT, item, player, true)`: "You have
                // obtained …", not the quest reward's "You have earned …".
                inventory::give_item_carrying(
                    world,
                    looter_client,
                    looter,
                    g.item_id,
                    g.count,
                    &src,
                    obtained_sm(&src, g.count),
                );
                // "Send messages to other party members about reward".
                use network::server_packets::{SmParam, sm_ids};
                let looter_name = crate::game_loop::helpers::player_name_or_empty(world, looter);
                let sm = if g.count > 1 {
                    server_packets::system_message_with(
                        sm_ids::C1_HAS_OBTAINED_S3_S2,
                        &[
                            SmParam::Text(looter_name),
                            SmParam::ItemName(g.item_id),
                            SmParam::Long(g.count),
                        ],
                    )
                } else {
                    server_packets::system_message_with(
                        sm_ids::C1_HAS_OBTAINED_S2,
                        &[SmParam::Text(looter_name), SmParam::ItemName(g.item_id)],
                    )
                };
                crate::game_loop::party::broadcast_to_party(world, party_id, &sm, Some(looter));
            }
        }
        // `addAdena(PICKUP, count, null, true)` while the bag holds adena:
        // "You have earned $s1 adena.".
        _ if g.item_id == data::item_data::ADENA_ID
            && inventory::count_of(world, player_oid, g.item_id) > 0 =>
        {
            inventory::give_item_with_earned_message_carrying(
                world, client_id, player_oid, g.item_id, g.count, &src,
            );
        }
        _ => {
            // `addItem(PICKUP, target, null, true)`.
            inventory::give_item_carrying(
                world,
                client_id,
                player_oid,
                g.item_id,
                g.count,
                &src,
                obtained_sm(&src, g.count),
            );
            // "Auto-Equip arrows/bolts if player has a bow/crossbow and
            // player picks up arrows/bolts." Not for a combat flag (its own
            // branch in Java).
            if !combat_flag {
                crate::game_loop::combat::ranged::equip_picked_up_ammunition(
                    world, player_oid, g.item_id,
                );
            }
        }
    }
    if combat_flag {
        crate::game_loop::fort::flags::picked_up(world, player_oid, item_oid);
    }
    // Java `ON_PLAYER_ITEM_PICKUP` (the tutorial's Blue Gemstone listener).
    quests::notify_item_pickup(world, client_id, player_oid, g.item_id);
}

/// `Player.addItem(process, Item, reference, true)`'s message: a stack is
/// "You have obtained $s2 $s1(s).", a single enchanted item "You have
/// obtained +$s1 $s2.", anything else "You have obtained $s1.".
fn obtained_sm(src: &data::model::inventory::ItemInstance, count: i64) -> Vec<u8> {
    use network::server_packets::{SmParam, sm_ids};
    if count > 1 {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
            &[SmParam::ItemName(src.item_id), SmParam::Long(count)],
        )
    } else if src.enchant_level > 0 {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
            &[
                SmParam::Int(src.enchant_level),
                SmParam::ItemName(src.item_id),
            ],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_OBTAINED_S1,
            &[SmParam::ItemName(src.item_id)],
        )
    }
}

/// Java `PlayerInventory.validateCapacity(Item)` for a ground item: it needs a
/// slot unless it is a stackable already held, or a stackable herb
/// (`(getInventoryItemCount(id, -1) <= 0) && !hasExImmediateEffect()`).
/// Quest items, and a zero-slot add with `AutoLootSlotLimit` off, are measured
/// against the quest limit.
fn pickup_fits(
    world: &World,
    player: i32,
    item_id: i32,
    stackable: bool,
    herb: bool,
    is_quest: bool,
) -> bool {
    let held = inventory::count_of(world, player, item_id);
    let slots = i64::from(!stackable || (held <= 0 && !herb));
    crate::game_loop::stats::weight::validate_capacity_of(world, player, slots, is_quest)
}

/// `doPickupItem`'s herb branch: `handler.onItemUse(this, target, false)` on
/// the picked-up item, then `ItemManager.destroyItem` on what is left of it.
/// The item never reaches the client's bag: it is put in the inventory only
/// for the handler to find, and taken out again without an `InventoryUpdate`,
/// as the pet's pickup does.
fn use_picked_up_herb(
    world: &mut World,
    player: i32,
    item_oid: i32,
    src: &data::model::inventory::ItemInstance,
    count: i64,
) {
    {
        let World { data, objects, .. } = world;
        if let Some(inv) = objects.get_component_mut::<Inventory>(&player) {
            inv.insert_moved(&data.item_data, item_oid, src, count);
        }
    }
    // A stackable merges into a stack already held; that stack is the one used.
    let Some(used_oid) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| {
            inv.by_object_id(item_oid)
                .or_else(|| inv.first_of_item(src.item_id))
        })
        .map(|i| i.object_id)
    else {
        return;
    };
    let before = inventory::count_of(world, player, src.item_id);
    super::etc_item::use_item_by_object_id(world, player, used_oid);
    let spent = before - inventory::count_of(world, player, src.item_id);
    let left = count - spent;
    if left > 0
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
    {
        inv.remove_by_object_id(used_oid, left);
    }
}

/// Port of `clientpackets/RequestDropItem.runImpl`: drop `count` of an
/// inventory item onto the ground **at the requested location**. Quest items
/// and items the datapack marks `is_dropable="false"` are protected; a worn
/// item is unequipped first.
///
/// The client sends where it wants the item to land (the cursor position when
/// the stack is dragged out of the inventory), and Java validates it twice:
/// here, the request must be within 150 units in 2D and 50 in z of the player
/// (else SM 151, "You cannot discard something that far away from you"), and
/// again in `Item.dropMe`, which runs the surviving point through
/// `GeoEngine.getValidLocation` so an item can never be thrown through a wall
/// or a closed door onto ground the player couldn't walk to. Standing inside a
/// `ConditionZone` with `NoItemDrop` (`no_drop_item.xml`) refuses outright.
pub(crate) fn handle_request_drop_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::RequestDropItem::read(body) else {
        return;
    };
    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    // `(player == null) || player.isDead()`.
    if is_dead(world, player_oid) {
        return;
    }
    // `canDropItem()`, charged only for a living player.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::DropItem,
    ) {
        return;
    }
    let item = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.by_object_id(pkt.object_id).copied());
    let template = item.and_then(|it| world.data.item_data.get(it.item_id));
    let item_id = item.map_or(0, |it| it.item_id);
    let held = item.map_or(0, |it| it.count);
    let enchant = item.map_or(0, |it| it.enchant_level);
    let is_stackable = template.is_some_and(|t| t.is_stackable);
    let is_quest = template.is_some_and(|t| t.is_quest_item);
    // `Item.isDropable()`: the instance's rule (augmented, visual id), not
    // only the template's flag.
    let dropable = item.zip(template).is_some_and(|(it, t)| {
        crate::game_loop::items::item_lock::is_dropable(world, player_oid, &it, t)
    });
    let consumed_on_success =
        template.is_some_and(|t| t.default_action == ActionType::SkillReduceOnSkillSuccess);
    let Some(ppos) = maybe_position(world, player_oid) else {
        return;
    };
    // `player.isGM()`, bound once because the three gates below combine it
    // *differently*: the undroppable and quest-item gates want it together
    // with `Config.GM_TRADE_RESTRICTED_ITEMS` (**False** here), the
    // `TYPE2_QUEST` gate wants it on its own. Keeping both spellings next to each
    // other is what makes that asymmetry visible instead of looking like a
    // typo at one of the sites.
    let is_gm = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(|p| p.is_gm(&world.data));
    let gm_bound_exempt = world.cfg.general.gm_trade_restricted_items && is_gm;
    // `(item.getItemType() == EtcItemType.PET_COLLAR) && player.havePetInvItems()`
    // — a collar whose pet is still carrying things may not be thrown away;
    // the pet inventory would be stranded with no collar to reach it through.
    let loaded_collar = world.data.pet_data.is_pet_collar(item_id)
        && world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&player_oid)
            .is_some_and(|inv| !inv.0.items().is_empty());
    // Java's first refusal, one big OR: no such item, a zero count,
    // `validateItemManipulation` (the summoned pet's or the mount's collar,
    // an item an open request holds, a cursed weapon), discarding off
    // (`!Config.ALLOW_DISCARDITEM && !player.isGM()`), an undroppable item
    // (bound reward boxes), a loaded pet collar, or standing inside
    // `ZoneId.NO_ITEM_DROP`. An augmented item gets its own message.
    if item.is_none()
        || pkt.count == 0
        || !crate::game_loop::items::item_lock::validate_item_manipulation(
            world,
            player_oid,
            pkt.object_id,
        )
        || (!world.cfg.general.allow_discard_item && !is_gm)
        || (!dropable && !gm_bound_exempt)
        || loaded_collar
        || world.data.zone_data.no_item_drop_at(ppos.x, ppos.y, ppos.z)
    {
        let id = if item.is_some_and(|it| it.is_augmented()) {
            server_packets::sm_ids::THE_AUGMENTED_ITEM_CANNOT_BE_DISCARDED
        } else {
            server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED
        };
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(id, &[]),
        );
        return;
    }
    // `item.isQuestItem() && !(player.isGM() &&
    // GM_TRADE_RESTRICTED_ITEMS)` — the quest-item gate takes the same
    // exemption, unlike the trade window's, where `isQuestItem()` sits outside
    // the exempted parenthesis and refuses even a GM.
    if is_quest && !gm_bound_exempt {
        return;
    }
    // `_count > item.getCount()` refuses rather than clamping, so a forged
    // count cannot drop more than is held.
    if pkt.count > held {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED,
                &[],
            ),
        );
        return;
    }
    // `(PLAYER_SPAWN_PROTECTION > 0) && player.isInvul() && !player.isGM()`.
    // `Player.isInvul()` is the invul flag, a teleport in progress, or the
    // teleport protection; the spawn protection itself is not part of it.
    if world.cfg.character.player_spawn_protection > 0
        && crate::game_loop::combat::damage_message::is_invul(world, player_oid)
        && !is_gm
    {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED,
                &[],
            ),
        );
        return;
    }
    // Java's `_count < 0` and non-stackable `_count > 1` branches punish.
    if pkt.count < 0 || (!is_stackable && pkt.count > 1) {
        punishment::illegal_action(
            world,
            player_oid,
            &format!(
                "[RequestDropItem] player {player_oid} tried to drop item oid {} with count {}",
                pkt.object_id, pkt.count
            ),
        );
        return;
    }
    // `Config.JAIL_DISABLE_TRANSACTION && player.isJailed()`.
    if world.cfg.general.jail_disable_transaction
        && world
            .objects
            .get_component::<data::model::Player>(&player_oid)
            .is_some_and(|p| p.jailed)
    {
        items::send_item_message(world, client_id, "You cannot drop items in Jail.");
        return;
    }
    // `!player.getAccessLevel().allowTransaction()`.
    if !crate::game_loop::helpers::allows_transaction(world, player_oid) {
        items::send_item_message(
            world,
            client_id,
            "Transactions are disabled for your Access Level.",
        );
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(server_packets::sm_ids::NOTHING_HAPPENED, &[]),
        );
        return;
    }
    // `player.isProcessingTransaction() || player.isInStoreMode()` — a trade
    // in progress, or a shop owner discarding out from under a sale.
    if crate::game_loop::character::requests::is_processing_transaction(world, player_oid)
        || world
            .objects
            .get_component::<data::model::Player>(&player_oid)
            .is_some_and(|p| p.store_type != 0)
    {
        send_to_client(world, client_id, server_packets::system_message_with( server_packets::sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM, &[], ));
        return;
    }
    // `player.isFishing()` — "You cannot do that while fishing."
    if world
        .objects
        .get_component::<data::model::components::player::FishingSession>(&player_oid)
        .is_some_and(|f| f.is_fishing)
    {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_2,
                &[],
            ),
        );
        return;
    }
    // `player.isFlying()` — a silent return in Java (no message on a wyvern).
    if world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(|p| p.is_flying())
    {
        return;
    }
    // `player.hasItemRequest()` — an enchant, attribute or appearance window
    // is open, so the inventory is pinned until it resolves.
    if crate::game_loop::helpers::has_item_request(world, player_oid) {
        send_to_client(world, client_id, server_packets::system_message_with( server_packets::sm_ids::YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES, &[], ));
        return;
    }
    // "Cannot discard item that the skill is consuming": a cast whose skill
    // consumes this item, when the item pays only once the skill lands
    // (`SKILL_REDUCE_ON_SKILL_SUCCESS`).
    if consumed_on_success
        && world
            .objects
            .get_component::<data::model::components::combat::Casting>(&player_oid)
            .and_then(|c| world.data.skill_data.get(c.0.skill_id, c.0.skill_level))
            .is_some_and(|skill| skill.item_consume_id == item_id)
    {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED,
                &[],
            ),
        );
        return;
    }
    // `ItemTemplate.TYPE2_QUEST == item.getTemplate().getType2()` — a second,
    // wider quest gate than the `isQuestItem()` flag above: it catches the
    // quest-typed items whose template never sets that flag.
    //
    // **Its exemption is `is_gm` alone.** Java writes
    // `&& !player.isGM()` here, with no
    // `GM_TRADE_RESTRICTED_ITEMS`, unlike the two gates above which require
    // both. So on this dist's `False` a GM clears this gate and is still
    // stopped by the `isQuestItem()` one. Ported as written; the port
    // previously had no exemption on this gate at all.
    if world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.type2 == TYPE2_QUEST)
        && !is_gm
    {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED_OR_EXCHANGED,
                &[],
            ),
        );
        return;
    }
    // `!player.isInsideRadius2D(_x, _y, 0, 150) || (Math.abs(_z - player.getZ()) > 50)`.
    // Note Java's radius test is 2D and *inclusive* (`distance <= radius`),
    // while the z test is a strict `>`.
    let dx = (pkt.x - ppos.x) as i64;
    let dy = (pkt.y - ppos.y) as i64;
    if ((dx * dx) + (dy * dy)) > (DROP_RADIUS * DROP_RADIUS)
        || (pkt.z - ppos.z).abs() > DROP_MAX_Z_DIFF
    {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::YOU_CANNOT_DISCARD_SOMETHING_THAT_FAR_AWAY_FROM_YOU,
                &[],
            ),
        );
        return;
    }
    // `canManipulateWithItemId`: a transformation's item block.
    if !super::item_lock::can_manipulate(world, player_oid, item_id) {
        items::send_item_message(world, client_id, "You cannot use this item.");
        return;
    }
    // "Do not drop items when casting known skills to avoid exploits." Java
    // walks the player's `SkillCaster`s and refuses if any of them is a skill
    // the character actually knows, then repeats the test for the *queued*
    // skill. The port holds one cast at a time, so one lookup covers both.
    // The message quotes the skill by name, as Java's does:
    // `"You cannot drop an item while casting " + skill.getName() + "."`.
    if let Some(casting) = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&player_oid)
        && world
            .objects
            .get_component::<data::model::components::skills::SkillBook>(&player_oid)
            .is_some_and(|book| book.0.contains_key(&casting.0.skill_id))
    {
        // The fallback covers the 15 dist skills that declare `name=""` (and
        // an id that never parsed at all). Java would print its empty
        // `getName()` straight through — "…while casting ." — so this is a
        // deliberate cosmetic deviation, not a missing lookup.
        let text = match world.data.skill_data.name(casting.0.skill_id) {
            Some(name) => format!("You cannot drop an item while casting {name}."),
            None => "You cannot drop an item while casting.".to_string(),
        };
        items::send_item_message(world, client_id, &text);
        return;
    }
    // The same refusal for a known skill waiting in the queue
    // (`player.getQueuedSkill()`), which a swing can hold with no cast on.
    if let Some(data::model::components::combat::QueuedAction::Skill { skill_id, .. }) = world
        .objects
        .get_component::<data::model::components::combat::QueuedAction>(&player_oid)
        .copied()
        && world
            .objects
            .get_component::<data::model::components::skills::SkillBook>(&player_oid)
            .is_some_and(|book| book.0.contains_key(&skill_id))
    {
        let text = match world.data.skill_data.name(skill_id) {
            Some(name) => format!("You cannot drop an item while casting {name}."),
            None => "You cannot drop an item while casting.".to_string(),
        };
        items::send_item_message(world, client_id, &text);
        return;
    }
    let count = pkt.count;

    // `if (item.isEquipped())`: `unEquipItemInSlot`, `broadcastUserInfo` and
    // a full `sendItemList()` before the drop (no `InventoryUpdate`).
    let worn = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player_oid)
        .is_some_and(|inv| inv.paperdoll_slot_of(pkt.object_id).is_some());
    if worn {
        items::unequip_recording(world, client_id, player_oid, pkt.object_id);
        crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
        inventory::send_inventory_item_list(world, player_oid);
    }

    let src = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player_oid)
        .and_then(|inv| inv.by_object_id(pkt.object_id).copied());
    let Some(change) =
        inventory::remove_inventory_item_change(world, player_oid, pkt.object_id, count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player_oid, vec![change]);
    // `Item.dropMe` → `GeoEngine.getValidLocation(dropper, x, y, z)`, inside
    // `spawn_ground_item_carrying`: the item lands short of a wall/closed door
    // rather than on the far side of it.
    spawn_ground_item_carrying(
        world,
        item_id,
        count,
        enchant,
        (pkt.x, pkt.y, pkt.z),
        player_oid,
        DropSource::Player,
        src,
    );
    // Java logs a GM's drop to `GMAudit` (a log file the port does not keep),
    // and warns every GM of an adena drop of a million or more.
    if item_id == data::item_data::ADENA_ID && count >= 1_000_000 {
        let name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
        let msg = format!(
            "Character ({name}) has dropped ({count})adena at ({},{},{})",
            pkt.x, pkt.y, pkt.z
        );
        tracing::warn!("{msg}");
        punishment::broadcast_message_to_gms(world, &msg);
    }
}

/// `ItemsOnGroundManager.load()`'s world half: put every persisted row back on
/// the ground, and re-arm the decay each one still has coming.
///
/// Java re-adds an item to `ItemsAutoDestroy` only when it is **not** protected
/// (`dropTime > -1`) and the relevant destroy clock is on. The port schedules
/// the same decay, but against the *remaining* lifetime rather than the whole
/// of it: `drop_time` is wall-clock, so an item that lay for 500 s of its 600 s
/// before the restart has 100 s left, not 600. Java's `addItem` restamps
/// `setDropTime(now)` and so gives every reloaded item a fresh full delay,
/// which lets a server restarted often keep its ground litter for ever (J,
/// fixed: the stored stamp is honoured).
///
/// Rows whose item template is gone from the datapack are dropped, matching
/// Java's `getTemplate() == null` guard on the same path.
pub(crate) fn restore_from_db(world: &mut World, rows: &[db::GroundItemRow]) -> usize {
    let now = commons::util::now_millis();
    let mut restored = 0;
    for row in rows {
        if world.data.item_data.get(row.item_id).is_none() {
            continue;
        }
        // A fresh id, as `spawn_ground_item` takes. Java's ids are persistent
        // (`IdManager`), so its stored id is still free; the port's ground
        // and NPC ids restart from `FIRST_NPC_OBJECT_ID` every boot, and
        // spawning under the stored one would despawn whatever already holds
        // it (or be despawned by the next NPC that takes it). Round 13.
        let object_id = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        world.stored_ground_items.insert(object_id, row.object_id);
        // `load`'s recycle step: with `DestroyPlayerDroppedItem` on, a
        // protected row (`-1`) is restamped now, equipable ones only with
        // `DestroyEquipableItem`, so it decays like a fresh drop. Round 13.
        let general = &world.cfg.general;
        let drop_time_ms = if row.drop_time_ms == -1
            && general.destroy_dropped_player_item
            && (general.destroy_equipable_player_item || !row.equipable)
        {
            now
        } else {
            row.drop_time_ms
        };
        let region = region_of(row.x, row.y, row.z);
        world.ground_item_regions.insert(region, object_id);
        world.objects.spawn(
            object_id,
            (
                GroundItem {
                    object_id,
                    item_id: row.item_id,
                    count: row.count,
                    enchant: row.enchant_level,
                    // Loot protection is *not* persisted: Java's `_ownerId` and
                    // its `ResetOwner` task are both in-memory, so a restart
                    // frees a reserved drop for anyone. Ported as written.
                    owner_id: 0,
                    owner_until_tick: 0,
                    protect_owner: 0,
                    protect_until_tick: 0,
                    drop_time_ms,
                    carried: None,
                },
                Position {
                    x: row.x,
                    y: row.y,
                    z: row.z,
                    heading: 0,
                },
                RegionCell(region),
            ),
        );
        // `dropTime == -1` is Java's protected flag: no decay was ever armed.
        if drop_time_ms >= 0
            && let Some(delay_secs) = auto_destroy_delay(world, row.item_id, DropSource::Npc)
        {
            let elapsed_ms = (now - drop_time_ms).max(0);
            let remaining_ms = (delay_secs as i64 * 1000 - elapsed_ms).max(0);
            world.scheduler.schedule(
                autodestroy_sweep_tick(world.tick + data::model::ticks::ms_to_ticks(remaining_ms)),
                ScheduledTask::GroundItemDecay {
                    item_object_id: object_id,
                },
            );
        }
        restored += 1;
    }
    restored
}

/// `ItemsOnGroundManager.run()`'s game-thread half: gather the live set for
/// [`db::DbCommand::StoreGroundItems`].
///
/// A no-op when `SaveDroppedItem` is off — Java's `run()` returns immediately,
/// and its `save`/`removeObject` never populate the set in the first place.
pub(crate) fn store_all(world: &mut World) {
    if !world.cfg.general.save_dropped_item {
        return;
    }
    let mut items: Vec<db::GroundItemRow> = Vec::new();
    world
        .objects
        .for_each_mut::<(&GroundItem, &Position)>(|(g, pos)| {
            items.push(db::GroundItemRow {
                object_id: g.object_id,
                item_id: g.item_id,
                count: g.count,
                enchant_level: g.enchant,
                x: pos.x,
                y: pos.y,
                z: pos.z,
                drop_time_ms: g.drop_time_ms,
                equipable: false,
            });
        });
    // An instance does not outlive the server, nor does what lies in it.
    items.retain(|row| instance_of(world, row.object_id) == 0);
    // Java skips cursed weapons: `CursedWeaponsManager` owns their row and
    // would otherwise write a second one. Also fills in `equipable`, which the
    // loader uses only for the `DestroyEquipableItem` recycle sweep.
    items.retain(|row| !super::cursed_weapon::is_cursed_item(world, row.item_id));
    // A combat flag does not outlive its siege.
    items.retain(|row| row.item_id != data::model::fort::COMBAT_FLAG);
    for row in &mut items {
        row.equipable = world
            .data
            .item_data
            .get(row.item_id)
            .is_some_and(|t| t.is_equipable());
    }
    // An item whose dropper is still unsaved would be stored here and in their
    // rows: save them first.
    for row in &items {
        crate::game_loop::net::store_linked_players(world, row.object_id);
    }
    world.stored_ground_items = items
        .iter()
        .map(|row| (row.object_id, row.object_id))
        .collect();
    let _ = world.db.send(db::DbCommand::StoreGroundItems { items });
}
