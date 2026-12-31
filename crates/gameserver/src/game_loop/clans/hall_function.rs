//! The first purchase is paid from the buyer's inventory, each renewal from the
//! clan warehouse; a function that cannot renew is removed.

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::clan_hall::ActiveFunction;
use data::model::components::skills::Reuses;
use data::model::components::stats::Vitals;
use db::DbCommand;

const ALLOWED_BUFFS: &[i32] = &[
    4342, 4343, 4344, 4346, 4345, 15374, 15375, 4347, 4349, 4350, 4348, 15376, 15377, 4351, 4352,
    4353, 4358, 4354, 15380, 15381, 15382, 4355, 4356, 4357, 4359, 4360,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffCastOutcome {
    Cast,
    NotAllowed,
    NotEnoughMp,
    OnReuse,
}

pub(crate) fn cast_hall_buff(
    world: &mut World,
    npc_oid: i32,
    player_oid: i32,
    token: &str,
) -> BuffCastOutcome {
    let Some((skill_id, skill_lvl)) = token
        .split_once('_')
        .and_then(|(id, lvl)| Some((id.parse().ok()?, lvl.parse::<i32>().ok()?)))
    else {
        return BuffCastOutcome::NotAllowed;
    };
    if !ALLOWED_BUFFS.contains(&skill_id) {
        return BuffCastOutcome::NotAllowed;
    }
    let Some(skill) = skill_by_id(world, skill_id, skill_lvl) else {
        return BuffCastOutcome::NotAllowed;
    };
    let cost = f64::from(skill.mp_consume + skill.mp_initial_consume);
    let npc_mp = world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .map_or(0.0, |v| v.cur_mp);
    if npc_mp < cost {
        return BuffCastOutcome::NotEnoughMp;
    }
    let on_reuse = world
        .objects
        .get_component::<Reuses>(&npc_oid)
        .and_then(|r| r.0.get(&skill.reuse_key()))
        .is_some_and(|r| r.until_tick > world.tick);
    if on_reuse {
        return BuffCastOutcome::OnReuse;
    }
    crate::game_loop::npc::cast::cast_checked(world, npc_oid, player_oid, &skill);
    BuffCastOutcome::Cast
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionOutcome {
    Bought,
    NoSuchFunction,
    AlreadyActive,
    NotEnough,
}

pub(crate) fn function_level(world: &World, hall_id: i32, func_id: i32) -> i32 {
    world
        .clan_hall_functions
        .get(&hall_id)
        .and_then(|f| f.get(&func_id))
        .map_or(0, |f| f.level)
}

pub(crate) fn active_function_value(world: &World, hall_id: i32, type_name: &str) -> Option<f64> {
    let func_id = world.data.residence_functions.id_of_type(type_name)?;
    let level = function_level(world, hall_id, func_id);
    if level == 0 {
        return None;
    }
    world
        .data
        .residence_functions
        .level(func_id, level)
        .map(|l| l.value)
}

pub(crate) fn buy_function(
    world: &mut World,
    hall_id: i32,
    buyer_oid: i32,
    func_id: i32,
    level: i32,
    now: i64,
) -> FunctionOutcome {
    let Some(tpl) = world
        .data
        .residence_functions
        .level(func_id, level)
        .copied()
    else {
        return FunctionOutcome::NoSuchFunction;
    };
    let has = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&buyer_oid)
        .is_some_and(|inv| inv.count_of(tpl.cost_id) >= tpl.cost_count);
    if !has {
        return FunctionOutcome::NotEnough;
    }
    if function_level(world, hall_id, func_id) == level {
        return FunctionOutcome::AlreadyActive;
    }
    let client_id = crate::game_loop::helpers::client_for_player(world, buyer_oid).unwrap_or(0);
    if tpl.cost_id == ADENA_ID {
        crate::game_loop::character::inventory::reduce_adena(
            world,
            client_id,
            buyer_oid,
            tpl.cost_count,
        );
    } else if crate::game_loop::character::inventory::take_items(
        world,
        client_id,
        buyer_oid,
        tpl.cost_id,
        tpl.cost_count,
    ) {
        crate::game_loop::character::inventory::send_disappeared(
            world,
            client_id,
            tpl.cost_id,
            tpl.cost_count,
        );
    }

    let expiration = now + tpl.duration_ms;
    set_function(world, hall_id, func_id, level, expiration);
    FunctionOutcome::Bought
}

pub(crate) fn set_function(
    world: &mut World,
    hall_id: i32,
    func_id: i32,
    level: i32,
    expiration: i64,
) {
    world
        .clan_hall_functions
        .entry(hall_id)
        .or_default()
        .insert(func_id, ActiveFunction { level, expiration });
    let _ = world.db.send(DbCommand::SaveResidenceFunction {
        residence_id: hall_id,
        func_id,
        level,
        expiration,
    });
    arm_function_expiry(world, hall_id, func_id);
}

pub(crate) fn remove_function(world: &mut World, hall_id: i32, func_id: i32) -> bool {
    let removed = world
        .clan_hall_functions
        .get_mut(&hall_id)
        .is_some_and(|f| f.remove(&func_id).is_some());
    if removed {
        let _ = world.db.send(DbCommand::RemoveResidenceFunction {
            residence_id: hall_id,
            func_id,
        });
    }
    removed
}

pub(crate) fn arm_function_expiry(world: &mut World, hall_id: i32, func_id: i32) {
    let now = commons::util::now_millis();
    let Some(expiration) = world
        .clan_hall_functions
        .get(&hall_id)
        .and_then(|f| f.get(&func_id))
        .map(|f| f.expiration)
    else {
        return;
    };
    let delay_ms = (expiration - now).max(0).to_i32();
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(delay_ms),
        ScheduledTask::ClanHallFunctionExpire { hall_id, func_id },
    );
}

fn remove_expired_function(world: &mut World, hall_id: i32, func_id: i32) {
    remove_function(world, hall_id, func_id);
    let owner_id = world.clan_halls.get(&hall_id).map_or(0, |h| h.owner_id);
    let pkt = agit_deco_info(world, hall_id);
    crate::game_loop::clans::broadcast_to_clan(world, owner_id, &pkt);
}

pub(crate) fn handle_function_expiry(world: &mut World, hall_id: i32, func_id: i32) {
    let now = commons::util::now_millis();
    // A newer purchase may have replaced the function since this expiry was
    // armed.
    let Some(level) = world
        .clan_hall_functions
        .get(&hall_id)
        .and_then(|f| f.get(&func_id))
        .filter(|f| f.expiration <= now)
        .map(|f| f.level)
    else {
        return;
    };
    let Some(tpl) = world
        .data
        .residence_functions
        .level(func_id, level)
        .copied()
    else {
        remove_expired_function(world, hall_id, func_id);
        return;
    };
    let owner_id = world.clan_halls.get(&hall_id).map_or(0, |h| h.owner_id);
    let can_pay = owner_id != 0
        && world
            .clans
            .get(&owner_id)
            .is_some_and(|c| c.warehouse.0.count_of(tpl.cost_id) >= tpl.cost_count);

    if !can_pay {
        remove_expired_function(world, hall_id, func_id);
        return;
    }
    if let Some(clan) = world.clans.get_mut(&owner_id) {
        clan.warehouse.0.remove_item(tpl.cost_id, tpl.cost_count);
    }
    crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, owner_id);
    set_function(world, hall_id, func_id, level, now + tpl.duration_ms);
}

/// Stage 0, 1 or 2 per decoration, twelve bytes in the client's order; the step
/// from 1 to 2 depends on the hall's grade. `MP_REGEN` and ITEM each fill two
/// slots and the crystal is always 0.
pub(crate) fn agit_deco_info(world: &World, hall_id: i32) -> Vec<u8> {
    use data::model::clan_hall::ClanHallGrade as G;
    let grade = world.clan_halls.get(&hall_id).map_or(G::None, |h| h.grade);
    let level = |type_name: &str| -> i32 {
        world
            .data
            .residence_functions
            .id_of_type(type_name)
            .and_then(|func_id| {
                world
                    .clan_hall_functions
                    .get(&hall_id)
                    .and_then(|f| f.get(&func_id))
            })
            .map_or(0, |f| f.level)
    };
    let stage = |lvl: i32, low: bool| -> u8 {
        if lvl == 0 {
            0
        } else if low {
            1
        } else {
            2
        }
    };

    let plain_stage = |type_name: &str| -> u8 {
        let lvl = level(type_name);
        stage(lvl, lvl < 2)
    };

    let mut w = commons::network::PacketWriter::new();
    w.write_u8(network::server_packets::opcodes::AGIT_DECO_INFO);
    w.write_i32(hall_id);

    let hp = level("HP_REGEN");
    w.write_u8(stage(
        hp,
        (grade == G::None && hp < 2)
            || (grade == G::D && hp < 3)
            || (grade == G::C && hp < 4)
            || (grade == G::B && hp < 5),
    ));
    let mp = level("MP_REGEN");
    let mp_stage = stage(
        mp,
        ((grade == G::None || grade == G::D) && mp < 2)
            || (grade == G::C && mp < 3)
            || (grade == G::B && mp < 4),
    );
    w.write_u8(mp_stage);
    w.write_u8(mp_stage);
    w.write_u8(plain_stage("EXP_RESTORE"));
    w.write_u8(plain_stage("TELEPORT"));
    w.write_u8(0);
    w.write_u8(plain_stage("CURTAIN"));
    let item = level("ITEM");
    let item_stage = stage(item, (grade == G::None && item < 2) || item < 3);
    w.write_u8(item_stage);
    let buff = level("BUFF");
    w.write_u8(stage(
        buff,
        (grade == G::None && buff < 2)
            || (grade == G::D && buff < 4)
            || (grade == G::C && buff < 5)
            || (grade == G::B && buff < 8),
    ));
    w.write_u8(plain_stage("OUTERFLAG"));
    w.write_u8(plain_stage("PLATFORM"));
    w.write_u8(item_stage);
    w.into_bytes()
}
