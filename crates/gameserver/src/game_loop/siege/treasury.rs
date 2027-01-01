use crate::game_loop::character::inventory;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::castle::TaxType;
use data::zone_data::ZoneKind;
use db::DbCommand;

pub(crate) fn tax_percent(world: &World, castle_id: i32, tax_type: TaxType) -> i32 {
    world
        .castle(castle_id)
        .map_or(0, |castle| castle.tax_percent(&world.cfg.feature, tax_type))
}

pub(crate) fn tax_rate(world: &World, castle_id: i32, tax_type: TaxType) -> f64 {
    f64::from(tax_percent(world, castle_id, tax_type)) / 100.0
}

pub(crate) fn npc_tax_castle(world: &World, npc_oid: i32) -> Option<i32> {
    if crate::game_loop::helpers::instance_of(world, npc_oid) != 0 {
        return None;
    }
    let pos = world
        .objects
        .get_component::<data::model::components::space::Position>(&npc_oid)?;
    world
        .data
        .zone_data
        .zone_at(ZoneKind::Tax, pos.x, pos.y, pos.z)
        .map(|zn| zn.castle_id)
        .filter(|&id| id > 0)
}

pub(crate) fn npc_tax_rate(world: &World, npc_oid: i32) -> f64 {
    npc_tax_castle(world, npc_oid).map_or(0.0, |id| tax_rate(world, id, TaxType::Buy))
}

pub(crate) fn handle_tax_payment(world: &mut World, npc_oid: i32, amount: i64) {
    if amount <= 0 {
        return;
    }
    if let Some(castle_id) = npc_tax_castle(world, npc_oid) {
        add_to_treasury(world, castle_id, amount);
    }
}

pub(crate) fn treasury(world: &World, castle_id: i32) -> i64 {
    world.castle(castle_id).map_or(0, |c| c.treasury)
}

/// The liege's cut comes off the payer's tax even when the liege castle is
/// unowned: it then evaporates.
pub(crate) fn add_to_treasury(world: &mut World, castle_id: i32, amount: i64) {
    if !is_owned(world, castle_id) {
        return;
    }
    let mut amount = amount;
    if let Some(liege_id) = liege_castle_id(world, castle_id) {
        // The liege's buy rate, whatever side the payer is.
        let liege_tax = (amount.to_f64() * tax_rate(world, liege_id, TaxType::Buy)).to_i64();
        if is_owned(world, liege_id) {
            add_to_treasury(world, liege_id, liege_tax);
        }
        amount -= liege_tax;
    }
    add_to_treasury_no_tax(world, castle_id, amount);
}

/// Returns false, changing nothing, for an unowned castle or a withdrawal above
/// the balance. A credit above `MaxAdena` is clamped.
pub(crate) fn add_to_treasury_no_tax(world: &mut World, castle_id: i32, amount: i64) -> bool {
    if !is_owned(world, castle_id) {
        return false;
    }
    let max_adena = world.cfg.character.max_adena;
    let Some(castle) = world.castle_mut(castle_id) else {
        return false;
    };
    if amount < 0 {
        let debit = -amount;
        if castle.treasury < debit {
            return false;
        }
        castle.treasury -= debit;
    } else if castle.treasury.saturating_add(amount) > max_adena {
        castle.treasury = max_adena;
    } else {
        castle.treasury += amount;
    }
    let treasury = castle.treasury;
    let _ = world.db.send(DbCommand::UpdateCastleTreasury {
        castle_id,
        treasury,
    });
    true
}

/// The vault is written at once, so the player is saved first: a crash in
/// between can lose the money but not leave it with both.
pub(crate) fn add_from_player(world: &mut World, player_oid: i32, castle_id: i32, amount: i64) {
    if is_owned(world, castle_id) {
        crate::game_loop::net::store_player_now(world, player_oid);
        add_to_treasury_no_tax(world, castle_id, amount);
    }
}

fn is_owned(world: &World, castle_id: i32) -> bool {
    crate::game_loop::siege::owner_clan_id_opt(world, castle_id).is_some()
}

fn liege_castle_id(world: &World, castle_id: i32) -> Option<i32> {
    let name = world
        .castles
        .iter()
        .find(|c| c.id == castle_id)?
        .name
        .to_lowercase();
    let liege = match name.as_str() {
        "schuttgart" | "goddard" => "rune",
        "dion" | "giran" | "gludio" | "innadril" | "oren" => "aden",
        _ => return None,
    };
    data::model::named::find_named(&world.castles, liege).map(|c| c.id)
}

/// Indexed by castle id (1..=9); index 0 is unused.
const CASTLE_CIRCLETS: [i32; 10] = [0, 6838, 6835, 6839, 6837, 6840, 6834, 6836, 8182, 8183];

pub(crate) fn circlet_of(castle_id: i32) -> i32 {
    if (1..10).contains(&castle_id) {
        CASTLE_CIRCLETS[castle_id.to_usize()]
    } else {
        0
    }
}

pub(crate) fn remove_circlet(world: &mut World, member_oid: i32, castle_id: i32) {
    let circlet_id = circlet_of(castle_id);
    if circlet_id == 0 {
        return;
    }
    if !world
        .objects
        .has_component::<data::model::inventory::Inventory>(&member_oid)
    {
        let _ = world.db.send(db::DbCommand::DeleteOwnerItemsByItemId {
            owner_id: member_oid,
            item_id: circlet_id,
        });
        return;
    }
    // A worn circlet is unequipped before it is destroyed, so the paperdoll
    // keeps no deleted object.
    let equipped_oid = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&member_oid)
        .and_then(|inv| {
            inv.equipped_items()
                .into_iter()
                .find(|i| i.item_id == circlet_id)
                .map(|i| i.object_id)
        });
    if let Some(oid) = equipped_oid
        && let Some(inv) = world
            .objects
            .get_component_mut::<data::model::inventory::Inventory>(&member_oid)
    {
        inv.unequip_item(oid);
    }
    let changes = crate::game_loop::items::destroy_item_by_id(world, member_oid, circlet_id, 1);
    if changes.is_empty() {
        return;
    }
    inventory::send_inventory_update(world, member_oid, &changes);
    crate::game_loop::character::player_info::broadcast_user_info(world, member_oid);
}

pub(crate) fn remove_circlets_from_clan(world: &mut World, clan_id: i32, castle_id: i32) {
    if !world.cfg.character.remove_castle_circlets {
        return;
    }
    let members: Vec<i32> = world
        .clans
        .get(&clan_id)
        .map_or_default(|c| c.members.iter().map(|m| m.char_id).collect());
    for oid in members {
        remove_circlet(world, oid, castle_id);
    }
}

use crate::game_loop::scheduler::ScheduledTask;
use data::model::castle::CastleFunc;

pub(crate) fn castle_function(world: &World, castle_id: i32, func_type: i32) -> Option<CastleFunc> {
    world.castle_functions.get(&(castle_id, func_type)).copied()
}

pub(crate) fn remove_castle_function(world: &mut World, castle_id: i32, func_type: i32) {
    if world
        .castle_functions
        .remove(&(castle_id, func_type))
        .is_some()
    {
        let _ = world.db.send(DbCommand::DeleteCastleFunction {
            castle_id,
            func_type,
        });
    }
}

fn put_castle_function(world: &mut World, castle_id: i32, func_type: i32, func: CastleFunc) {
    world.castle_functions.insert((castle_id, func_type), func);
    let _ = world.db.send(DbCommand::SaveCastleFunction {
        castle_id,
        func_type,
        func,
    });
}

pub(crate) fn store_castle_functions(world: &mut World, functions: Vec<(i32, i32, CastleFunc)>) {
    for (castle_id, func_type, func) in functions {
        world.castle_functions.insert((castle_id, func_type), func);
    }
}

/// Armed after the clans have loaded: an overdue period is paid from the clan
/// warehouse at once.
pub(crate) fn arm_castle_function_renewals(world: &mut World) {
    let now = commons::util::now_millis();
    let mut funcs: Vec<((i32, i32), CastleFunc)> = world
        .castle_functions
        .iter()
        .map(|(k, f)| (*k, *f))
        .collect();
    funcs.sort_by_key(|(k, _)| *k);
    for ((castle_id, func_type), func) in funcs {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks((func.end_time - now).max(0)) + 1,
            ScheduledTask::CastleFunctionRenew {
                castle_id,
                func_type,
                charge_warehouse: true,
                due: func.end_time,
            },
        );
    }
}

/// `lvl == 0` deactivates. The caller has already taken the lease. A fresh
/// purchase stamps the end time without charging; a cheaper or equal level
/// rides the paid period, a costlier one restarts it.
pub(crate) fn update_castle_function(
    world: &mut World,
    castle_id: i32,
    func_type: i32,
    level: i32,
    lease: i64,
    rate_ms: i64,
) {
    if level == 0 && lease == 0 {
        remove_castle_function(world, castle_id, func_type);
        return;
    }
    let existing = castle_function(world, castle_id, func_type);
    match existing {
        Some(old) if lease <= old.lease => {
            put_castle_function(
                world,
                castle_id,
                func_type,
                CastleFunc {
                    level,
                    lease,
                    rate_ms: old.rate_ms,
                    end_time: old.end_time,
                },
            );
        }
        _ => {
            let end_time = if existing.is_some() { -1 } else { 0 };
            put_castle_function(
                world,
                castle_id,
                func_type,
                CastleFunc {
                    level,
                    lease,
                    rate_ms,
                    end_time,
                },
            );
            world.scheduler.schedule(
                world.tick + 1,
                ScheduledTask::CastleFunctionRenew {
                    castle_id,
                    func_type,
                    charge_warehouse: false,
                    due: end_time,
                },
            );
        }
    }
}

/// With `charge_warehouse == false` (right after a purchase) only the end time
/// is stamped.
pub(crate) fn handle_function_renew(
    world: &mut World,
    castle_id: i32,
    func_type: i32,
    charge_warehouse: bool,
    due: i64,
) {
    let Some(func) = castle_function(world, castle_id, func_type).filter(|f| f.end_time == due)
    else {
        return;
    };
    let Some(owner_id) = crate::game_loop::siege::owner_clan_id_opt(world, castle_id) else {
        return;
    };
    let can_pay = world
        .clans
        .get(&owner_id)
        .is_some_and(|c| c.warehouse.0.count_of(57) >= func.lease);
    if charge_warehouse && !can_pay {
        remove_castle_function(world, castle_id, func_type);
        return;
    }
    if charge_warehouse {
        if let Some(clan) = world.clans.get_mut(&owner_id) {
            clan.warehouse.0.remove_item(57, func.lease);
        }
        crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, owner_id);
    }
    let rate = func.rate_ms;
    let renewed = CastleFunc {
        end_time: commons::util::now_millis() + rate,
        ..func
    };
    put_castle_function(world, castle_id, func_type, renewed);
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(rate),
        ScheduledTask::CastleFunctionRenew {
            castle_id,
            func_type,
            charge_warehouse: true,
            due: renewed.end_time,
        },
    );
}

fn door_upgrade_key(door_id: i32) -> String {
    format!("CastleDoorUpgrade_{door_id}")
}

fn trap_upgrade_key(castle_id: i32, tower_index: i32) -> String {
    format!("CastleTrapUpgrade_{castle_id}_{tower_index}")
}

pub(crate) fn door_upgrade_ratio(world: &World, door_id: i32) -> i32 {
    crate::game_loop::upkeep::global_vars::get_i64(world, &door_upgrade_key(door_id), 1)
        .max(1)
        .to_i32()
}

/// Unlike `find_shared_door`, this does not skip instance door copies.
fn find_upgradable_door(world: &World, door_id: i32) -> Option<i32> {
    let mut doors = world.door_regions.values().flatten().copied();
    doors.find(|&oid| crate::game_loop::npc::doors::has_door_id(world, oid, door_id))
}

pub(crate) fn set_door_upgrade(world: &mut World, door_id: i32, ratio: i32) {
    crate::game_loop::upkeep::global_vars::set(world, &door_upgrade_key(door_id), &ratio);
    apply_door_upgrade(world, door_id, ratio);
}

/// A ratio below 1 is clamped: an upgrade never shrinks a door.
fn apply_door_upgrade(world: &mut World, door_id: i32, ratio: i32) {
    let base = world.data.door_data.get(door_id).map_or(0, |t| t.hp_max);
    let oid = find_upgradable_door(world, door_id);
    if let Some(oid) = oid
        && let Some(d) = world
            .objects
            .get_component_mut::<data::model::door::Door>(&oid)
    {
        d.current_hp = base.saturating_mul(ratio.max(1));
    }
}

pub(crate) fn apply_door_upgrades_at_boot(world: &mut World) {
    let upgraded: Vec<(i32, i32)> = world
        .global_vars
        .iter()
        .filter_map(|(k, v)| {
            let door_id = k.strip_prefix("CastleDoorUpgrade_")?.parse::<i32>().ok()?;
            let ratio = v.parse::<i32>().ok()?;
            (ratio > 1).then_some((door_id, ratio))
        })
        .collect();
    for (door_id, ratio) in upgraded {
        apply_door_upgrade(world, door_id, ratio);
    }
}

pub(crate) fn trap_upgrade_level(world: &World, castle_id: i32, tower_index: i32) -> i32 {
    crate::game_loop::upkeep::global_vars::get_i64(
        world,
        &trap_upgrade_key(castle_id, tower_index),
        0,
    )
    .to_i32()
}

/// The flame towers read the level when they next spawn.
pub(crate) fn set_trap_upgrade(world: &mut World, castle_id: i32, tower_index: i32, level: i32) {
    crate::game_loop::upkeep::global_vars::set(
        world,
        &trap_upgrade_key(castle_id, tower_index),
        &level,
    );
}

pub(crate) fn remove_upgrade(world: &mut World, castle_id: i32) {
    for oid in super::doors::castle_door_oids(world, castle_id) {
        let Some(door_id) = world
            .objects
            .get_component::<data::model::door::Door>(&oid)
            .map(|d| d.door_id)
        else {
            continue;
        };
        crate::game_loop::upkeep::global_vars::remove(world, &door_upgrade_key(door_id));
        let base = world.data.door_data.get(door_id).map_or(0, |t| t.hp_max);
        if let Some(d) = world
            .objects
            .get_component_mut::<data::model::door::Door>(&oid)
        {
            d.current_hp = d.current_hp.min(base);
        }
    }
    let trap_prefix = trap_upgrade_key(castle_id, 0);
    let trap_prefix = trap_prefix.trim_end_matches('0');
    let traps: Vec<String> = world
        .global_vars
        .keys()
        .filter(|k| {
            k.strip_prefix(trap_prefix)
                .is_some_and(|i| i.parse::<i32>().is_ok())
        })
        .cloned()
        .collect();
    for key in traps {
        crate::game_loop::upkeep::global_vars::remove(world, &key);
    }
    let functions: Vec<i32> = world
        .castle_functions
        .keys()
        .filter(|&&(c, _)| c == castle_id)
        .map(|&(_, func_type)| func_type)
        .collect();
    for func_type in functions {
        remove_castle_function(world, castle_id, func_type);
    }
}

pub(crate) fn banish_foreigners(world: &mut World, castle_id: i32) {
    let owner = crate::game_loop::siege::owner_clan_id_opt(world, castle_id).unwrap_or(0);
    crate::game_loop::space::zones::banish_foreigners(world, castle_id, owner);
}
