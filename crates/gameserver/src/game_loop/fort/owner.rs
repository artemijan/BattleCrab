//! Who holds a fortress, what it earns them and what they rent
//! (`Fort.setOwner`, `FortUpdater`, `FortFunction`).

use super::{FortTimer, announce, npcs, save, schedule};
use crate::db::DbCommand;
use crate::game_loop::clans;
use crate::game_loop::fort::is_under_siege;
use crate::model::castle::CastleFunc;
use crate::model::fort::{FortRole, STATE_CONTRACTED, STATE_INDEPENDENT, STATE_UNDECIDED};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;
use commons::util::now_millis;

const ADENA: i32 = crate::data::item_data::ADENA_ID;
const HOUR_MS: i64 = 3_600_000;

/// `Clan.getFortId()`: the fortress the clan holds, 0 for none.
pub(crate) fn fort_of(world: &World, clan_id: i32) -> i32 {
    if clan_id == 0 {
        return 0;
    }
    world
        .forts
        .values()
        .find(|f| f.owner_id == clan_id)
        .map_or(0, |f| f.id)
}

/// `Fort.setFortState`.
fn set_state(world: &mut World, fort_id: i32, state: i32, castle_id: i32) {
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.state = state;
        fort.castle_id = castle_id;
        save(world, fort_id);
    }
}

/// `CastleAmbassador`'s `signed` and `rejected`: the owner's answer, after
/// which the envoys leave.
pub(crate) fn decide_contract(world: &mut World, fort_id: i32, state: i32, castle_id: i32) {
    if npcs::undecided(world, fort_id) {
        set_state(world, fort_id, state, castle_id);
        npcs::dismiss_envoys(world, fort_id);
    }
}

/// `Fort.setOwner(clan, updateClansReputation)`. `false` when the clan has a
/// castle: the rebels take the fortress back and the siege goes on.
pub(crate) fn set_owner(world: &mut World, fort_id: i32, clan_id: i32, reputation: bool) -> bool {
    let Some(old) = world.forts.get(&fort_id).map(|f| f.owner_id) else {
        return false;
    };
    if !world.clans.contains_key(&clan_id) {
        return false;
    }
    announce(
        world,
        fort_id,
        sm_ids::THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED,
        &[SmParam::CastleName(fort_id)],
    );
    if old != 0 && old != clan_id {
        let lost = world.cfg.feature.loose_fort_points;
        clans::add_clan_reputation(world, old, -lost);
        clans::dismount_leader_wyvern(world, old);
        remove_owner(world, fort_id);
    }
    npcs::despawn(world, fort_id, |r| r == FortRole::Envoy);
    set_state(world, fort_id, STATE_UNDECIDED, 0);
    if world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0) {
        announce(
            world,
            fort_id,
            sm_ids::THE_REBEL_ARMY_RECAPTURED_THE_FORTRESS,
            &[],
        );
        return false;
    }
    if reputation {
        let points = world.cfg.feature.take_fort_points;
        clans::add_clan_reputation(world, clan_id, points);
    }
    let other = fort_of(world, clan_id);
    if other != 0 && other != fort_id {
        remove_owner(world, other);
    }
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.supply_level = 0;
        fort.owner_id = clan_id;
        fort.last_owned_time = now_millis();
    }
    save(world, fort_id);
    npcs::set_flag_visible(world, fort_id, true);
    npcs::spawn_envoys(world, fort_id);

    let name = clans::clan_name_or_empty(world, clan_id);
    let victory = server_packets::system_message_with(
        sm_ids::S1_IS_VICTORIOUS_IN_THE_FORTRESS_BATTLE_OF_S2,
        &[SmParam::Text(name), SmParam::CastleName(fort_id)],
    );
    world.broadcast_to_all_online(&victory);
    clans::broadcast_pledge_info(world, clan_id);
    let music = server_packets::play_music("Siege_Victory");
    clans::broadcast_to_clan(world, clan_id, &music);

    let frequency = update_ms(world);
    start_updater(world, fort_id, frequency, HOUR_MS);
    super::end_siege(world, fort_id);
    clans::grant_residential_skills_to_clan(world, clan_id, fort_id);
    true
}

/// `Fort.removeOwner` and, as every caller but a new owner does or means,
/// `setFortState(0, 0)`.
pub(crate) fn remove_owner(world: &mut World, fort_id: i32) {
    let Some(clan_id) = world.forts.get(&fort_id).map(|f| f.owner_id) else {
        return;
    };
    if clan_id == 0 {
        return;
    }
    if is_under_siege(world, fort_id) {
        super::leave_side(world, fort_id, clan_id);
    }
    clans::strip_residential_skills_from_clan(world, clan_id, fort_id);
    let mut functions = Vec::new();
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.owner_id = 0;
        fort.last_owned_time = 0;
        fort.supply_level = 0;
        fort.state = STATE_UNDECIDED;
        fort.castle_id = 0;
        fort.owner_task = None;
        fort.envoy_task = None;
        fort.next_update_tick = 0;
        functions.extend(fort.functions.keys().copied());
    }
    save(world, fort_id);
    for func_type in functions {
        remove_function(world, fort_id, func_type);
    }
    npcs::despawn(world, fort_id, |r| r == FortRole::Envoy);
    npcs::set_flag_visible(world, fort_id, false);
    clans::broadcast_pledge_info(world, clan_id);
}

fn update_ms(world: &World) -> i64 {
    (i64::from(world.cfg.feature.fortress_update_minutes) * super::MINUTE_MS).max(1)
}

fn start_updater(world: &mut World, fort_id: i32, first_ms: i64, own_time_ms: i64) {
    let limited = world.cfg.feature.fortress_max_own_hours > 0;
    let next = world.tick + crate::model::ticks::ms_to_ticks(first_ms);
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    let seq = fort.arm();
    fort.owner_task = Some(seq);
    fort.next_update_tick = next;
    schedule(world, fort_id, first_ms, FortTimer::Update { seq });
    if limited {
        schedule(world, fort_id, own_time_ms, FortTimer::MaxOwnTime { seq });
    }
}

/// `Fort.load`'s updaters, in step with when the fortress was taken. One kept
/// too long goes back to the rebels after a minute, with no periodic update
/// before that (Java schedules the `MAX_OWN_TIME` check alone; the port also
/// ran the update, which could add a Blood Oath in that minute).
pub(super) fn resume_updater(world: &mut World, fort_id: i32) {
    let Some(since) = world.forts.get(&fort_id).map(|f| f.last_owned_time) else {
        return;
    };
    let frequency = update_ms(world);
    let owned = (now_millis() - since).max(0);
    let limit = i64::from(world.cfg.feature.fortress_max_own_hours) * HOUR_MS;
    if limit > 0 && owned >= limit {
        let Some(fort) = world.forts.get_mut(&fort_id) else {
            return;
        };
        let seq = fort.arm();
        fort.owner_task = Some(seq);
        fort.next_update_tick = 0;
        schedule(
            world,
            fort_id,
            super::MINUTE_MS,
            FortTimer::MaxOwnTime { seq },
        );
        return;
    }
    start_updater(world, fort_id, frequency - owned % frequency, HOUR_MS);
}

/// `FortUpdaterType.PERIODIC_UPDATE`.
pub(super) fn periodic_update(world: &mut World, fort_id: i32, seq: u64) {
    let frequency = update_ms(world);
    let next = world.tick + crate::model::ticks::ms_to_ticks(frequency);
    let (fee, max_supply) = (
        world.cfg.feature.fortress_fee_for_castle,
        world.cfg.feature.fortress_max_supply_level,
    );
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    fort.next_update_tick = next;
    let (owner, state, castle) = (fort.owner_id, fort.state, fort.castle_id);
    set_blood_oaths(world, owner, |n| n + 1);
    if state == STATE_CONTRACTED {
        if take_from_warehouse(world, owner, fee) {
            crate::game_loop::siege::treasury::add_to_treasury_no_tax(world, castle, fee);
            if let Some(fort) = world.forts.get_mut(&fort_id) {
                fort.supply_level = (fort.supply_level + 1).min(max_supply);
            }
            save(world, fort_id);
        } else {
            set_state(world, fort_id, STATE_INDEPENDENT, 0);
        }
    }
    schedule(world, fort_id, frequency, FortTimer::Update { seq });
}

/// `Clan.increaseBloodOathCount` / `resetBloodOathCount`.
pub(super) fn set_blood_oaths(world: &mut World, clan_id: i32, f: impl Fn(i32) -> i32) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.blood_oath_count = f(clan.blood_oath_count);
    let count = clan.blood_oath_count;
    let _ = world
        .db
        .send(DbCommand::UpdateClanBloodOath { clan_id, count });
}

/// `FortUpdaterType.MAX_OWN_TIME`.
pub(super) fn check_max_own_time(world: &mut World, fort_id: i32, seq: u64) {
    let hours = world.cfg.feature.fortress_max_own_hours;
    let owned = world
        .forts
        .get(&fort_id)
        .map_or(0, |f| f.owned_seconds(now_millis()));
    if owned > hours * 3600 {
        remove_owner(world, fort_id);
    } else {
        schedule(world, fort_id, HOUR_MS, FortTimer::MaxOwnTime { seq });
    }
}

/// `Fort.getTimeTillRebelArmy()`, in seconds.
pub(crate) fn seconds_till_rebels(world: &World, fort_id: i32) -> i32 {
    let hours = i64::from(world.cfg.feature.fortress_max_own_hours);
    match world.forts.get(&fort_id).map(|f| f.last_owned_time) {
        None | Some(0) => 0,
        Some(since) => ((since + hours * HOUR_MS - now_millis()) / 1000) as i32,
    }
}

/// `Fort.getTimeTillNextFortUpdate()`, in seconds.
pub(crate) fn seconds_till_next_update(world: &World, fort_id: i32) -> i64 {
    world
        .forts
        .get(&fort_id)
        .map_or(0, |f| f.next_update_tick.saturating_sub(world.tick) as i64)
        / 10
}

fn take_from_warehouse(world: &mut World, clan_id: i32, amount: i64) -> bool {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return false;
    };
    if clan.warehouse.0.count_of(ADENA) < amount {
        return false;
    }
    clan.warehouse.0.remove_item(ADENA, amount);
    crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
    true
}

/// `Fort.removeFunction`.
pub(crate) fn remove_function(world: &mut World, fort_id: i32, func_type: i32) {
    if let Some(fort) = world.forts.get_mut(&fort_id)
        && fort.functions.remove(&func_type).is_some()
    {
        let _ = world
            .db
            .send(DbCommand::DeleteFortFunction { fort_id, func_type });
    }
}

/// `Fort.updateFunctions`. The caller took the fee. A better function starts a
/// new period; a cheaper one keeps the one that is paid.
pub(crate) fn update_function(
    world: &mut World,
    fort_id: i32,
    func_type: i32,
    level: i32,
    lease: i64,
    rate_ms: i64,
) {
    if level == 0 {
        remove_function(world, fort_id, func_type);
        return;
    }
    let Some(fort) = world.forts.get(&fort_id) else {
        return;
    };
    match fort.functions.get(&func_type) {
        Some(old) if lease <= old.lease => {
            let func = CastleFunc {
                level,
                lease,
                ..*old
            };
            put_function(world, fort_id, func_type, func);
        }
        _ => start_period(
            world,
            fort_id,
            func_type,
            CastleFunc {
                level,
                lease,
                rate_ms,
                end_time: 0,
            },
        ),
    }
}

fn put_function(world: &mut World, fort_id: i32, func_type: i32, func: CastleFunc) {
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.functions.insert(func_type, func);
        let _ = world.db.send(DbCommand::SaveFortFunction {
            fort_id,
            func_type,
            func,
        });
    }
}

fn start_period(world: &mut World, fort_id: i32, func_type: i32, mut func: CastleFunc) {
    let due = now_millis() + func.rate_ms;
    func.end_time = due;
    put_function(world, fort_id, func_type, func);
    schedule(
        world,
        fort_id,
        func.rate_ms,
        FortTimer::Function { func_type, due },
    );
}

/// `loadFunctions`: each period runs on.
pub(super) fn resume_functions(world: &mut World, fort_id: i32) {
    let Some(fort) = world.forts.get(&fort_id) else {
        return;
    };
    let periods: Vec<(i32, i64)> = fort
        .functions
        .iter()
        .map(|(&func_type, f)| (func_type, f.end_time))
        .collect();
    for (func_type, due) in periods {
        schedule(
            world,
            fort_id,
            due - now_millis(),
            FortTimer::Function { func_type, due },
        );
    }
}

/// `FunctionTask`: the clan warehouse pays for the next period, or the
/// function is gone.
pub(super) fn function_period_ended(world: &mut World, fort_id: i32, func_type: i32, due: i64) {
    let Some(fort) = world.forts.get(&fort_id) else {
        return;
    };
    let owner = fort.owner_id;
    let Some(func) = fort
        .functions
        .get(&func_type)
        .copied()
        .filter(|f| f.end_time == due)
    else {
        return;
    };
    if take_from_warehouse(world, owner, func.lease) {
        start_period(world, fort_id, func_type, func);
    } else {
        remove_function(world, fort_id, func_type);
    }
}
