use super::cursed_weapon;
use crate::game_loop::character::{inventory, sit_stand};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::items;
use crate::game_loop::moderation::punishment;
use crate::game_loop::net::broadcast;
use crate::game_loop::party::command_channel;
use crate::game_loop::quests::{self, ItemEvent};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::kinds::ActionType;
use data::model::components::commerce::GroundItem;
use data::model::components::social::PartyRef;
use data::model::components::space::{InstanceId, Position, RegionCell};
use data::model::inventory::Inventory;
use data::model::region::region_of;
use network::client_packets as cp;
use network::server_packets::{self, GroundItemView};

const TYPE2_QUEST: i32 = 3;

const DROP_RADIUS: i64 = 150;

const DROP_MAX_Z_DIFF: i32 = 50;

/// 15 s during which only the killer and their party may pick the stack up.
/// Raid drops use `RaidLootRightsInterval` instead.
pub(crate) const LOOT_PROTECTION_TICKS: u64 = 150;

/// No-op when `owner_oid` is 0: that means owned by nobody, not by object 0.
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

pub(crate) const DROP_PROTECTION_TICKS: u64 = 150;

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

pub(crate) fn drop_protection_allows(world: &World, g: &GroundItem, actor_oid: i32) -> bool {
    if g.protect_owner == 0 || world.tick >= g.protect_until_tick || g.protect_owner == actor_oid {
        return true;
    }
    let party_of = |oid: i32| world.comp_opt::<PartyRef>(oid).map(|r| r.0);
    party_of(g.protect_owner).is_some_and(|p| party_of(actor_oid) == Some(p))
}

/// Two separate locks: ownership (a raid's command channel leader, else
/// `creature_oid` only with auto-loot off) and drop protection, which is always
/// set.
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DropSource {
    Player,
    Npc,
    /// Never auto-destroyed: the cursed weapon's own timer owns its lifetime.
    CursedWeapon,
}

/// A herb uses its own delay even when ordinary auto-destroy is off; a player's
/// drop needs `DestroyPlayerDroppedItem` and has no herb rule.
fn auto_destroy_delay(world: &World, item_id: i32, source: DropSource) -> Option<u64> {
    let g = &world.cfg.general;
    if g.protected_items.contains(&item_id) {
        return None;
    }
    let template = world.data.item_data.get(item_id);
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
            let equipable =
                template.is_some_and(data::item_data::template::ItemTemplate::is_equipable);
            g.autodestroy_item_after > 0
                && g.destroy_dropped_player_item
                && (!equipable || g.destroy_equipable_player_item)
        }
    };
    if !scheduled {
        return None;
    }
    Some(world.data.item_data.auto_destroy_ms(item_id).map_or(
        if herb {
            g.herb_auto_destroy_time
        } else {
            g.autodestroy_item_after
        },
        |ms| ms.to_u64() / 1000,
    ))
}

/// A protected drop is saved with drop time -1. Only a player's drop can be
/// protected.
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
                    .is_some_and(data::item_data::template::ItemTemplate::is_equipable)
                    && !g.destroy_equipable_player_item
            } else {
                true
            }
        }
    }
}

pub(crate) fn ground_item_view(world: &World, oid: i32) -> Option<GroundItemView> {
    let g = world.objects.get_component::<GroundItem>(&oid)?;
    let pos = world.objects.get_component::<Position>(&oid)?;
    let stackable = world
        .data
        .item_data
        .get(g.item_id)
        .is_some_and(|t| t.is_stackable);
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
            c.ensoul_options
                .iter()
                .filter(|&&id| id != 0)
                .count()
                .to_u8()
        }),
    })
}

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

/// The carried data is on the item before the toss is broadcast, so `DropItem`
/// writes it.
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
    let (x, y, z) = match maybe_position(world, dropper_oid).filter(|_| dropper_oid != 0) {
        Some(from) => world
            .geo_of(dropper_oid)
            .get_valid_location(from.x, from.y, from.z, x, y, z),
        None => (x, y, z),
    };
    let object_id = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    // Until the dropper is saved, their stored rows still hold the item.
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

/// Auto-destroy runs on a 5 s beat: an item decays at the first beat after its
/// due time.
fn autodestroy_sweep_tick(due: u64) -> u64 {
    crate::game_loop::scheduler::next_sweep_tick(due, 50, 50)
}

const RANDOM_ITEM_DROP_LIMIT: i32 = 70;

/// A non-stackable count becomes one object each, or only one when
/// `MultipleItemDrop` is off (the rest are lost).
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
    last
}

pub(crate) fn npc_drop_spot(world: &mut World, pos: &Position) -> (i32, i32, i32) {
    let x = pos.x + world.roll(RANDOM_ITEM_DROP_LIMIT * 2 + 1) - RANDOM_ITEM_DROP_LIMIT;
    let y = pos.y + world.roll(RANDOM_ITEM_DROP_LIMIT * 2 + 1) - RANDOM_ITEM_DROP_LIMIT;
    (x, y, pos.z + 20)
}

/// Taking the item out of the inventory is the caller's job.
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

pub(crate) fn handle_ground_item_decay(world: &mut World, item_object_id: i32) {
    let Some(region) = region_cell_of(world, item_object_id) else {
        return;
    };
    if !world.objects.has_component::<GroundItem>(&item_object_id) {
        return;
    }
    despawn_ground_item(world, item_object_id, region);
}

pub(crate) fn despawn_ground_item(
    world: &mut World,
    item_oid: i32,
    region: data::model::region::RegionKey,
) {
    let instance = instance_of(world, item_oid);
    // Must run while the item is still there: players out of view walk on to
    // its spot, which is read now.
    crate::game_loop::combat::players_forget_object(world, item_oid, region);
    world.objects.despawn(&item_oid);
    world.ground_item_regions.remove(&region, item_oid);
    // The stored row goes before any save of whoever takes it, or the next
    // start puts the item back on the ground.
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

/// If the dropper is not saved yet, they are saved together with the looter
/// (and the looter's party) from now on.
pub(crate) fn link_pickup(world: &mut World, ground_oid: i32, looter: i32) {
    if !world.unsaved_moves.contains(ground_oid) {
        return;
    }
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&looter)
        .and_then(|party| world.parties.get(&party.0))
        .map_or_default(|party| party.members.clone());
    world.unsaved_moves.link(ground_oid, looter);
    for member in party {
        world.unsaved_moves.link(ground_oid, member);
    }
}

pub(crate) fn remove_of_instance(world: &mut World, instance_id: i32) {
    let items = world
        .objects
        .filter_map::<(&GroundItem, &InstanceId, &RegionCell), _>(|(g, instance, region)| {
            (instance.0 == instance_id).then_some((g.object_id, region.0))
        });
    for (item, region) in items {
        despawn_ground_item(world, item, region);
    }
}

/// The enchant level must be passed across: the give path mints a new item
/// instance.
pub(crate) fn pickup_ground_item(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_oid: i32,
) {
    // Repeats the click path's check for callers with no pickup intention, such
    // as auto-play.
    if sit_stand::is_resting(world, player_oid) {
        send_action_failed(world, client_id);
        return;
    }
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
    let gear = template.is_some_and(|t| t.kind != data::item_data::kinds::ItemKind::Etc);
    let party_id = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&player_oid)
        .map(|r| r.0);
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
    // Picking anything up closes a MaintainEnchantment multisell, so its
    // prepared rows cannot be exchanged.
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
    // Must stay after the pickup gates above.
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
    if herb {
        use_picked_up_herb(world, player_oid, item_oid, &src, g.count);
        quests::notify_item_event(world, client_id, player_oid, g.item_id, ItemEvent::PickedUp);
        return;
    }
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
    // A combat flag stays with the picker, so it is never shared out to the
    // party.
    let picker_at = maybe_position(world, player_oid).map(|p| (p.x, p.y));
    match (party_id, picker_at) {
        (Some(party_id), Some(picker_at)) if !herb && !combat_flag => {
            if g.item_id == data::item_data::ADENA_ID {
                crate::game_loop::party::distribute_item(
                    world, party_id, player_oid, g.item_id, g.count, picker_at,
                );
            } else {
                let (looter, looter_client) =
                    party_looter(world, player_oid, client_id, g.item_id, picker_at);
                inventory::give_item_carrying(
                    world,
                    looter_client,
                    looter,
                    g.item_id,
                    g.count,
                    &src,
                    obtained_sm(&src, g.count),
                );
                announce_party_loot(world, party_id, looter, g.item_id, g.count);
            }
        }
        _ if g.item_id == data::item_data::ADENA_ID
            && inventory::count_of(world, player_oid, g.item_id) > 0 =>
        {
            inventory::give_item_with_earned_message_carrying(
                world, client_id, player_oid, g.item_id, g.count, &src,
            );
        }
        _ => {
            inventory::give_item_carrying(
                world,
                client_id,
                player_oid,
                g.item_id,
                g.count,
                &src,
                obtained_sm(&src, g.count),
            );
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
    quests::notify_item_event(world, client_id, player_oid, g.item_id, ItemEvent::PickedUp);
}

pub(crate) fn party_looter(
    world: &mut World,
    picker: i32,
    picker_client: u32,
    item_id: i32,
    picker_at: (i32, i32),
) -> (i32, u32) {
    let looter = crate::game_loop::party::item_looter(world, picker, item_id, false, picker_at);
    match crate::game_loop::helpers::client_for_player(world, looter) {
        Some(client) => (looter, client),
        None => (picker, picker_client),
    }
}

pub(crate) fn announce_party_loot(
    world: &World,
    party_id: u32,
    looter: i32,
    item_id: i32,
    count: i64,
) {
    use network::server_packets::{SmParam, sm_ids};
    let looter_name = crate::game_loop::helpers::player_name_or_empty(world, looter);
    let sm = if count > 1 {
        server_packets::system_message_with(
            sm_ids::C1_HAS_OBTAINED_S3_S2,
            &[
                SmParam::Text(looter_name),
                SmParam::ItemName(item_id),
                SmParam::Long(count),
            ],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::C1_HAS_OBTAINED_S2,
            &[SmParam::Text(looter_name), SmParam::ItemName(item_id)],
        )
    };
    crate::game_loop::party::broadcast_to_party(world, party_id, &sm, Some(looter));
}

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

/// The herb is put in the inventory only for the handler to find, and is
/// removed without an `InventoryUpdate`.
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

pub(crate) fn handle_request_drop_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::RequestDropItem::read(body) else {
        return;
    };
    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    if is_dead(world, player_oid) {
        return;
    }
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
    let dropable = item.zip(template).is_some_and(|(it, t)| {
        crate::game_loop::items::item_lock::is_dropable(world, player_oid, &it, t)
    });
    let consumed_on_success =
        template.is_some_and(|t| t.default_action == ActionType::SkillReduceOnSkillSuccess);
    let Some(ppos) = maybe_position(world, player_oid) else {
        return;
    };
    // The GM exemptions differ on purpose: the undroppable and quest-item gates
    // also need `GM_TRADE_RESTRICTED_ITEMS`, the quest-type gate needs only GM.
    let is_gm = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(|p| p.is_gm(&world.data));
    let gm_bound_exempt = world.cfg.general.gm_trade_restricted_items && is_gm;
    let loaded_collar = world.data.pet_data.is_pet_collar(item_id)
        && world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&player_oid)
            .is_some_and(|inv| !inv.0.items().is_empty());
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
        || world
            .data
            .zone_data
            .has_condition_at(ppos.x, ppos.y, ppos.z, |c| c.no_item_drop)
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
    if is_quest && !gm_bound_exempt {
        return;
    }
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
    if world.cfg.general.jail_disable_transaction
        && world
            .objects
            .get_component::<data::model::Player>(&player_oid)
            .is_some_and(|p| p.jailed)
    {
        items::send_item_message(world, client_id, "You cannot drop items in Jail.");
        return;
    }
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
    if crate::game_loop::character::requests::is_trading_or_in_store(world, player_oid) {
        send_to_client(world, client_id, server_packets::system_message_with( server_packets::sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM, &[], ));
        return;
    }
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
    if world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(data::model::Player::is_flying)
    {
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, player_oid) {
        send_to_client(world, client_id, server_packets::system_message_with( server_packets::sm_ids::YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES, &[], ));
        return;
    }
    if consumed_on_success
        && crate::game_loop::items::item_lock::consumed_by_cast(world, player_oid, item_id)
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
    let dx = i64::from(pkt.x - ppos.x);
    let dy = i64::from(pkt.y - ppos.y);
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
    if !super::item_lock::can_manipulate(world, player_oid, item_id) {
        items::send_item_message(world, client_id, "You cannot use this item.");
        return;
    }
    if let Some(casting) = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&player_oid)
        && world
            .objects
            .get_component::<data::model::components::skills::SkillBook>(&player_oid)
            .is_some_and(|book| book.0.contains_key(&casting.0.skill_id))
    {
        let text = match world.data.skill_data.name(casting.0.skill_id) {
            Some(name) => format!("You cannot drop an item while casting {name}."),
            None => "You cannot drop an item while casting.".to_string(),
        };
        items::send_item_message(world, client_id, &text);
        return;
    }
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
    inventory::send_inventory_update(world, player_oid, &[change]);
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

/// Each decay is armed for what is left of the item's lifetime, not a fresh
/// full delay.
pub(crate) fn restore_from_db(world: &mut World, rows: &[db::GroundItemRow]) -> usize {
    let now = commons::util::now_millis();
    let mut restored = 0;
    for row in rows {
        if world.data.item_data.get(row.item_id).is_none() {
            continue;
        }
        // Takes a fresh id: ground and NPC ids restart every boot, so the
        // stored one may already be taken or be reused.
        let object_id = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        world.stored_ground_items.insert(object_id, row.object_id);
        // With `DestroyPlayerDroppedItem` on, a protected row (`-1`) is
        // restamped now so that it decays.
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
        if drop_time_ms >= 0
            && let Some(delay_secs) = auto_destroy_delay(world, row.item_id, DropSource::Npc)
        {
            let elapsed_ms = (now - drop_time_ms).max(0);
            let remaining_ms = (delay_secs.to_i64() * 1000 - elapsed_ms).max(0);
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
    items.retain(|row| instance_of(world, row.object_id) == 0);
    // Cursed weapons have their own row; storing one here would write a second.
    items.retain(|row| !super::cursed_weapon::is_cursed_item(world, row.item_id));
    items.retain(|row| row.item_id != data::model::fort::COMBAT_FLAG);
    for row in &mut items {
        row.equipable = world
            .data
            .item_data
            .get(row.item_id)
            .is_some_and(data::item_data::template::ItemTemplate::is_equipable);
    }
    // An item whose dropper is unsaved would be stored here and in their rows:
    // save them first.
    for row in &items {
        crate::game_loop::net::store_linked_players(world, row.object_id);
    }
    world.stored_ground_items = items
        .iter()
        .map(|row| (row.object_id, row.object_id))
        .collect();
    let _ = world.db.send(db::DbCommand::StoreGroundItems { items });
}
