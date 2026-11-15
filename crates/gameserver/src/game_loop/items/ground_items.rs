//! Ground items (`ItemsOnGroundManager`): items lying in the world as entities
//! with [`GroundItem`]/[`Position`]/[`RegionCell`], indexed in
//! `World::ground_item_regions`. Created by a player drop (`RequestDropItem`) or
//! monster death with auto-loot off, made visible to players entering the
//! region (`SpawnItem`, via `visibility`), and picked up by a click (`Action` →
//! [`pickup_ground_item`]).

use super::cursed_weapon;
use crate::game_loop::character::{inventory, sit_stand};
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::moderation::punishment;
use crate::game_loop::net::broadcast;
use crate::game_loop::party::command_channel;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::{items, quests};
use crate::model::components::commerce::GroundItem;
use crate::model::components::space::{Position, RegionCell};
use crate::model::inventory::Inventory;
use crate::network::client_packets as cp;
use crate::network::server_packets::{self, GroundItemView};
use crate::scheduler::ScheduledTask;
use crate::world::{World, region_of};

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

/// `DropProtection.PROTECTED_MILLIS_TIME`.
const DROP_PROTECTION_MS: u64 = 15_000;

/// `DropProtection.protect(creature)`: hold the item for `owner` (and its
/// party) for 15 s, replacing any earlier protection.
pub(crate) fn protect(world: &mut World, ground_oid: i32, owner: i32) {
    let until = world.tick + crate::scheduler::ms_to_ticks(DROP_PROTECTION_MS);
    if let Some(g) = world.objects.get_component_mut::<GroundItem>(&ground_oid) {
        g.protect_owner = owner;
        g.protect_until_tick = until;
    }
}

/// `DropProtection.tryPickUp(actor)`: free when unprotected, else only the
/// protecting creature or a member of its party. (`tryPickUp(Pet)` asks with
/// the owner.) Java's clan clause is commented out.
pub(crate) fn try_pick_up(world: &World, g: &GroundItem, actor: i32) -> bool {
    if g.protect_owner == 0 || world.tick >= g.protect_until_tick {
        return true;
    }
    if g.protect_owner == actor {
        return true;
    }
    let party_of = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::social::PartyRef>(&oid)
            .map(|r| r.0)
    };
    party_of(g.protect_owner).is_some_and(|p| party_of(actor) == Some(p))
}

/// `Item.pickupMe(creature)`: a player's `MaintainEnchantment` multisell
/// closes, `GetItem` goes out from the picker, a mercenary ticket's posting is
/// undone, the item leaves the world, and a player's pickup reaches the
/// scripts (`ON_PLAYER_ITEM_PICKUP`).
pub(crate) fn pickup_me(world: &mut World, creature: i32, item_oid: i32) {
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
    let is_player = world
        .objects
        .has_component::<crate::model::Player>(&creature);
    if is_player
        && world
            .objects
            .get_component::<crate::model::components::commerce::ActiveMultisell>(&creature)
            .and_then(|m| world.data.multisells.get(m.list_id))
            .is_some_and(|l| l.maintain_enchantment)
    {
        world
            .objects
            .remove_component::<crate::model::components::commerce::ActiveMultisell>(&creature);
    }
    let region = region_cell_of(world, item_oid).unwrap_or_else(|| region_of(pos.x, pos.y, pos.z));
    broadcast::broadcast_near_region(
        world,
        region,
        &server_packets::get_item(creature, item_oid, pos.x, pos.y, pos.z),
    );
    crate::game_loop::siege::remove_mercenary_ticket(world, item_oid, pos.x, pos.y, pos.z);
    despawn_ground_item(world, item_oid, region);
    if is_player
        && let Some(client_id) = crate::game_loop::helpers::client_for_player(world, creature)
    {
        quests::notify_item_pickup(world, client_id, creature, g.item_id);
    }
}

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
/// addItem` gates in `Player.dropItem` / `Npc.dropItem`.
///
/// **Herbs run their own clock.** Java's gate is
/// `((AUTODESTROY_ITEM_AFTER > 0) && !hasExImmediateEffect()) ||
/// ((HERB_AUTO_DESTROY_TIME > 0) && hasExImmediateEffect())` — an *either/or*,
/// so a herb is scheduled off `AutoDestroyHerbTime` (60 s) whether or not the
/// ordinary destroyer is on, and never off the 600 s one.
fn auto_destroy_delay(world: &World, item_id: i32, source: DropSource) -> Option<u64> {
    let g = &world.cfg.general;
    if g.protected_items.contains(&item_id) {
        return None;
    }
    // `hasExImmediateEffect()` — the herb flag.
    let herb = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.ex_immediate_effect);
    let delay = if herb {
        g.herb_auto_destroy_time
    } else {
        g.autodestroy_item_after
    };
    if delay == 0 {
        return None;
    }
    match source {
        DropSource::CursedWeapon => None,
        DropSource::Npc => Some(delay),
        DropSource::Player => {
            if !g.destroy_dropped_player_item {
                return None;
            }
            let equipable = world
                .data
                .item_data
                .get(item_id)
                .is_some_and(|t| t.is_equipable());
            if equipable && !g.destroy_equipable_player_item {
                return None;
            }
            Some(delay)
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
    let object_id = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    let region = region_of(x, y, z);
    world
        .ground_item_regions
        .entry(region)
        .or_default()
        .push(object_id);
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
                // Java stamps `System.currentTimeMillis()` and flips it to -1
                // for a protected item; the auto-destroy decision below is the
                // same one, so reuse it rather than recomputing the gates.
                drop_time_ms: if auto_destroy_delay(world, item_id, source).is_some() {
                    commons::util::now_millis()
                } else {
                    -1
                },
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
    if let Some(view) = ground_item_view(world, object_id) {
        broadcast::broadcast_near_region(
            world,
            region,
            &server_packets::drop_item(dropper_oid, &view),
        );
    }
    // Auto-destroy scheduling, gated by General.ini: a player's drop persists
    // unless `DestroyPlayerDroppedItem` is set (dist default: off), while an NPC
    // drop decays after `AutoDestroyDroppedItemAfter`.
    if let Some(delay_secs) = auto_destroy_delay(world, item_id, source) {
        world.scheduler.schedule(
            world.tick + delay_secs * 10,
            ScheduledTask::GroundItemDecay {
                item_object_id: object_id,
            },
        );
    }
    object_id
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
/// `DeleteObject` to nearby).
pub(crate) fn despawn_ground_item(world: &mut World, item_oid: i32, region: crate::world::Region) {
    world.objects.despawn(&item_oid);
    if let Some(ids) = world.ground_item_regions.get_mut(&region) {
        ids.retain(|&id| id != item_oid);
    }
    broadcast::broadcast_near_region(world, region, &server_packets::delete_object(item_oid));
}

/// `Player.doPickupItem`: the checks, `pickupMe`, then where the item goes —
/// a herb is used on the spot, a cursed weapon or combat flag activates, and
/// anything else goes through the party's distribution or to the picker.
///
/// The **enchant level survives the round trip**. Java moves one `Item`
/// instance between containers; this port mints a fresh instance on the give
/// path, so `GroundItem::enchant` is passed across explicitly.
pub(crate) fn pickup_ground_item(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_oid: i32,
) {
    use crate::network::server_packets::{SmParam, sm_ids};
    // `CreatureAI.onIntentionPickUp`'s REST branch. The click path enforces it
    // up front in `combat::start_pickup_intent` (where Java has it); repeating
    // it here covers the callers that reach `doPickupItem` without an
    // intention — auto-play looting — and the case where the player sits down
    // mid-walk. Loot stays on the floor until they stand.
    if sit_stand::is_resting(world, player_oid) {
        send_action_failed(world, client_id);
        return;
    }
    // `isAlikeDead() || isFakeDeath()`.
    if crate::game_loop::helpers::is_alike_dead(world, player_oid) {
        return;
    }
    // `getActiveTradeList() != null`.
    if world
        .objects
        .has_component::<crate::model::components::commerce::Trade>(&player_oid)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
        );
        send_action_failed(world, client_id);
        return;
    }
    // `ActionFailed` and `StopMove` to the picker, whatever comes next.
    send_action_failed(world, client_id);
    if let Some(pos) = maybe_position(world, player_oid) {
        send_to_client(
            world,
            client_id,
            server_packets::stop_move(player_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    let Some(g) = world
        .objects
        .get_component::<GroundItem>(&item_oid)
        .cloned()
    else {
        send_action_failed(world, client_id);
        return;
    };
    let failed_s1 = |world: &World| {
        send_action_failed(world, client_id);
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
                &[SmParam::ItemName(g.item_id)],
            ),
        );
    };
    if !try_pick_up(world, &g, player_oid) {
        failed_s1(world);
        return;
    }
    let party = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&player_oid)
        .map(|r| r.0);
    let finders_keepers = party.is_none_or(|pid| {
        world
            .parties
            .get(&pid)
            .is_some_and(|p| p.distribution == crate::model::party::LootRule::FindersKeepers)
    });
    if finders_keepers
        && !crate::game_loop::stats::weight::validate_capacity_item(world, player_oid, g.item_id)
    {
        send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_INVENTORY_IS_FULL,
        );
        return;
    }
    let is_gm = world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.is_gm(&world.data));
    if crate::game_loop::combat::damage_message::is_invul(world, player_oid) && !is_gm {
        failed_s1(world);
        return;
    }
    // Loot protection: while owned, only the owner, their party, or their
    // command channel (raid drops) may take it.
    if g.owner_id != 0
        && world.tick < g.owner_until_tick
        && g.owner_id != player_oid
        && !command_channel::is_in_looter_party(world, player_oid, g.owner_id)
    {
        let sm = if g.item_id == crate::data::item_data::ADENA_ID {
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
    // "You can pickup only 1 combat flag."
    let combat_flag = crate::game_loop::siege::combat_flag::is_combat(g.item_id);
    if combat_flag && !crate::game_loop::siege::combat_flag::check_if_can_pickup(world, player_oid)
    {
        return;
    }
    // A cursed weapon lying on the ground curses whoever grabs it: its own
    // `pickupMe` and activation.
    if cursed_weapon::is_dropped_cursed(world, g.item_id) {
        cursed_weapon::try_pickup(world, client_id, player_oid, item_oid, g.item_id);
        return;
    }
    pickup_me(world, player_oid, item_oid);

    let Some((herb, kind)) = world
        .data
        .item_data
        .get(g.item_id)
        .map(|t| (t.ex_immediate_effect, t.kind))
    else {
        return;
    };
    if herb {
        // Auto-use herbs; the item itself is destroyed either way.
        crate::game_loop::items::etc_item::use_picked_herb(world, player_oid, g.item_id);
        return;
    }
    if combat_flag {
        inventory::add_picked_item(world, player_oid, g.item_id, g.count, g.enchant, true);
        crate::game_loop::siege::combat_flag::on_picked_up(world, client_id, player_oid, item_oid);
        return;
    }
    // "Attention: C1 has picked up …" for a weapon or armour, to everyone
    // who sees the picker.
    if matches!(
        kind,
        crate::data::item_data::kinds::ItemKind::Weapon
            | crate::data::item_data::kinds::ItemKind::Armor
    ) {
        let name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
        let sm = if g.enchant > 0 {
            server_packets::system_message_with(
                sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2_S3,
                &[
                    SmParam::Text(name),
                    SmParam::Int(g.enchant),
                    SmParam::ItemName(g.item_id),
                ],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2,
                &[SmParam::Text(name), SmParam::ItemName(g.item_id)],
            )
        };
        broadcast::broadcast_from(world, player_oid, &sm);
    }
    if let Some(pid) = party {
        crate::game_loop::party::distribute_picked_item(
            world, pid, player_oid, g.item_id, g.count, g.enchant,
        );
    } else if g.item_id == crate::data::item_data::ADENA_ID
        && world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&player_oid)
            .is_some_and(|inv| {
                inv.first_of_item(crate::data::item_data::ADENA_ID)
                    .is_some()
            })
    {
        inventory::add_adena(world, player_oid, g.count, true);
    } else {
        inventory::add_picked_item(world, player_oid, g.item_id, g.count, g.enchant, true);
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
    // Java's first refusal: no such item or `_count == 0` says "That item cannot
    // be discarded" (the augment variant for an augmented item). A negative
    // count of a real item is the punishment further on, so it falls through.
    let held_item = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.by_object_id(pkt.object_id).copied());
    if held_item.is_none() || pkt.count == 0 {
        let augmented = held_item.is_some_and(|it| it.is_augmented());
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                if augmented {
                    server_packets::sm_ids::AUGMENTED_ITEMS_CANNOT_BE_DROPPED
                } else {
                    server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED
                },
                &[],
            ),
        );
        return;
    }
    if pkt.count < 0 {
        punishment::illegal_action(
            world,
            player_oid,
            &format!(
                "[RequestDropItem] count < 0! player {player_oid} tried to drop item oid {}",
                pkt.object_id
            ),
        );
        return;
    }
    if !crate::game_loop::helpers::allow_transaction(world, player_oid) {
        crate::game_loop::helpers::send_message_to_player(
            world,
            player_oid,
            "Transactions are disabled for your Access Level.",
        );
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(server_packets::sm_ids::NOTHING_HAPPENED, &[]),
        );
        return;
    }
    // `validateItemManipulation`'s `isProcessingItem` leg: an item an open
    // window is using cannot be dropped. Java answers with the discard
    // refusal (or the augment one).
    if crate::game_loop::helpers::is_processing_item(world, player_oid, pkt.object_id) {
        let augmented = world
            .objects
            .get_component::<Inventory>(&player_oid)
            .and_then(|inv| inv.by_object_id(pkt.object_id))
            .is_some_and(|it| it.is_augmented());
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                if augmented {
                    server_packets::sm_ids::AUGMENTED_ITEMS_CANNOT_BE_DROPPED
                } else {
                    server_packets::sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED
                },
                &[],
            ),
        );
        return;
    }
    let Some((item_id, held, enchant, is_stackable, is_quest, dropable)) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.by_object_id(pkt.object_id).copied())
        .map(|it| {
            let t = world.data.item_data.get(it.item_id);
            (
                it.item_id,
                it.count,
                it.enchant_level,
                t.map(|t| t.is_stackable).unwrap_or(false),
                t.map(|t| t.is_quest_item).unwrap_or(false),
                t.is_some_and(|t| {
                    it.is_dropable(
                        t,
                        world.cfg.transmog.enabled,
                        world.cfg.character.alt_allow_augment_trade,
                        false,
                    )
                }),
            )
        })
    else {
        return;
    };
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
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.is_gm(&world.data));
    let gm_bound_exempt = world.cfg.general.gm_trade_restricted_items && is_gm;
    // `!Config.ALLOW_DISCARDITEM && !player.isGM()` — the
    // first clause of Java's big refusal, and the only one that turns dropping
    // off wholesale.
    if !world.cfg.general.allow_discard_item && !is_gm {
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
    // `(item.getItemType() == EtcItemType.PET_COLLAR) && player.havePetInvItems()`
    // — a collar whose pet is still carrying things may not be thrown away;
    // the pet inventory would be stranded with no collar to reach it through.
    let loaded_collar = world.data.pet_data.is_pet_collar(item_id)
        && world
            .objects
            .get_component::<crate::model::inventory::PetInventory>(&player_oid)
            .is_some_and(|inv| !inv.0.items().is_empty());
    // Java's first (big OR) refusal: `!item.isDropable()` — bound reward boxes
    // (`is_dropable="false"`) never reach the ground — a loaded pet collar, or
    // standing inside `ZoneId.NO_ITEM_DROP`. All answer
    // `THAT_ITEM_CANNOT_BE_DISCARDED`. `_count > item.getCount()` refuses with
    // the same message rather than clamping, so a forged count cannot drop
    // more than is held.
    if (!dropable && !gm_bound_exempt)
        || loaded_collar
        || pkt.count > held
        || world.data.zone_data.no_item_drop_at(ppos.x, ppos.y, ppos.z)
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
    // `item.isQuestItem() && !(player.isGM() &&
    // GM_TRADE_RESTRICTED_ITEMS)` — the quest-item gate takes the same
    // exemption, unlike the trade window's, where `isQuestItem()` sits outside
    // the exempted parenthesis and refuses even a GM.
    if (is_quest && !gm_bound_exempt) || (!is_stackable && pkt.count > 1) {
        return;
    }
    // `Config.JAIL_DISABLE_TRANSACTION && player.isJailed()`.
    if world.cfg.general.jail_disable_transaction
        && world
            .objects
            .get_component::<crate::model::Player>(&player_oid)
            .is_some_and(|p| p.jailed)
    {
        crate::game_loop::helpers::send_message(world, client_id, "You cannot drop items in Jail.");
        return;
    }
    // `player.getPrivateStoreType() != PrivateStoreType.NONE` — a shop owner
    // may not discard out from under an in-flight sale.
    if world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::helpers::is_processing_transaction(world, player_oid)
    {
        send_to_client(world, client_id, server_packets::system_message_with( server_packets::sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM, &[], ));
        return;
    }
    // `player.isFishing()` — "You cannot do that while fishing."
    if crate::game_loop::activities::fishing::is_fishing(world, player_oid) {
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
    // "Cannot discard item that the skill is consuming."
    if casting_consumes_item(world, player_oid, item_id, true) {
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
    // `player.isFlying()` — a silent return in Java (no message on a wyvern).
    if world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.is_flying())
    {
        return;
    }
    // `player.hasItemRequest()` — an item window is open, so the inventory
    // is pinned until it resolves.
    if crate::game_loop::helpers::has_item_request(world, player_oid) {
        send_to_client(world, client_id, server_packets::system_message_with( server_packets::sm_ids::YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES, &[], ));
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
    // `!player.getInventory().canManipulateWithItemId(item.getId())` — an
    // event's inventory block (CtF flag carriers) pins everything but adena.
    if !inventory::can_manipulate(world, player_oid, item_id) {
        crate::game_loop::helpers::send_message(world, client_id, "You cannot use this item.");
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
        .get_component::<crate::model::components::combat::Casting>(&player_oid)
        && world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&player_oid)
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
        crate::game_loop::helpers::send_message(world, client_id, &text);
        return;
    }
    let count = pkt.count;

    // Unequip first if worn (Java unequips before the drop, with its own update).
    items::unequip_if_worn(world, client_id, player_oid, pkt.object_id);

    let Some(change) =
        inventory::remove_inventory_item_change(world, player_oid, pkt.object_id, count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player_oid, vec![change]);
    // `Item.dropMe` → `GeoEngine.getValidLocation(dropper, x, y, z)`: walk the
    // cell line from the dropper to the requested point and stop at the last
    // walkable cell, so the item lands short of a wall/closed door rather than
    // on the far side of it.
    let (dx, dy, dz) = world
        .geo
        .get_valid_location(ppos.x, ppos.y, ppos.z, pkt.x, pkt.y, pkt.z);
    spawn_ground_item(
        world,
        item_id,
        count,
        enchant,
        dx,
        dy,
        dz,
        player_oid,
        DropSource::Player,
    );
    // A million adena or more on the ground is announced to the GMs.
    if item_id == crate::data::item_data::ADENA_ID && count >= 1_000_000 {
        let name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
        let msg = format!(
            "Character ({name}) has dropped ({count})adena at ({},{},{})",
            pkt.x, pkt.y, pkt.z
        );
        tracing::warn!("{msg}");
        crate::game_loop::admin::reload::broadcast_message_to_gms(world, &msg);
    }
}

/// `player.isCastingNow(s -> s.getSkill().getItemConsumeId() == itemId [&&
/// item.defaultAction == SKILL_REDUCE_ON_SKILL_SUCCESS])`: the item an
/// in-flight cast is going to consume. `reduce_on_success_only` is the drop
/// handler's narrower test.
pub(crate) fn casting_consumes_item(
    world: &World,
    player_oid: i32,
    item_id: i32,
    reduce_on_success_only: bool,
) -> bool {
    if reduce_on_success_only
        && !world.data.item_data.get(item_id).is_some_and(|t| {
            t.default_action == crate::data::item_data::kinds::ActionType::SkillReduceOnSkillSuccess
        })
    {
        return false;
    }
    world
        .objects
        .get_component::<crate::model::components::combat::Casting>(&player_oid)
        .and_then(|c| world.data.skill_data.get(c.0.skill_id, c.0.skill_level))
        .is_some_and(|sk| sk.item_consume_id == item_id)
}

/// `ItemsOnGroundManager.load()`'s world half: put every persisted row back on
/// the ground, and re-arm the decay each one still has coming.
///
/// Java re-adds an item to `ItemsAutoDestroy` only when it is **not** protected
/// (`dropTime > -1`) and the relevant destroy clock is on. The port schedules
/// the same decay, but against the *remaining* lifetime rather than the whole
/// of it: `drop_time` is wall-clock, so an item that lay for 500 s of its 600 s
/// before the restart has 100 s left, not 600. Java gets this right implicitly
/// by comparing timestamps in its sweep; here the scheduler holds ticks, which
/// do not survive a restart, so the arithmetic has to be done on the way in.
///
/// Rows whose item template is gone from the datapack are dropped, matching
/// Java's `getTemplate() == null` guard on the same path.
pub(crate) fn restore_from_db(world: &mut World, rows: &[crate::db::GroundItemRow]) -> usize {
    let now = commons::util::now_millis();
    let mut restored = 0;
    for row in rows {
        if world.data.item_data.get(row.item_id).is_none() {
            continue;
        }
        let region = region_of(row.x, row.y, row.z);
        world
            .ground_item_regions
            .entry(region)
            .or_default()
            .push(row.object_id);
        world.objects.spawn(
            row.object_id,
            (
                GroundItem {
                    object_id: row.object_id,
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
                    drop_time_ms: row.drop_time_ms,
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
        if row.drop_time_ms >= 0
            && let Some(delay_secs) = auto_destroy_delay(world, row.item_id, DropSource::Npc)
        {
            let elapsed_ms = (now - row.drop_time_ms).max(0);
            let remaining_ms = (delay_secs as i64 * 1000 - elapsed_ms).max(0);
            world.scheduler.schedule(
                world.tick + crate::scheduler::ms_to_ticks(remaining_ms),
                ScheduledTask::GroundItemDecay {
                    item_object_id: row.object_id,
                },
            );
        }
        restored += 1;
    }
    restored
}

/// `ItemsOnGroundManager.run()`'s game-thread half: gather the live set for
/// [`crate::db::DbCommand::StoreGroundItems`].
///
/// A no-op when `SaveDroppedItem` is off — Java's `run()` returns immediately,
/// and its `save`/`removeObject` never populate the set in the first place.
pub(crate) fn store_all(world: &mut World) {
    if !world.cfg.general.save_dropped_item {
        return;
    }
    let mut items: Vec<crate::db::GroundItemRow> = Vec::new();
    world
        .objects
        .for_each_mut::<(&GroundItem, &Position)>(|(g, pos)| {
            items.push(crate::db::GroundItemRow {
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
    // Java skips cursed weapons: `CursedWeaponsManager` owns their row and
    // would otherwise write a second one. Also fills in `equipable`, which the
    // loader uses only for the `DestroyEquipableItem` recycle sweep.
    items.retain(|row| !super::cursed_weapon::is_cursed_item(world, row.item_id));
    for row in &mut items {
        row.equipable = world
            .data
            .item_data
            .get(row.item_id)
            .is_some_and(|t| t.is_equipable());
    }
    let _ = world
        .db
        .send(crate::db::DbCommand::StoreGroundItems { items });
}
