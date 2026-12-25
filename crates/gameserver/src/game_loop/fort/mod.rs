//! Fortresses: Java `model/siege/{Fort, FortSiege, FortUpdater, CombatFlag}`
//! and their two managers.
//!
//! A fortress siege shares the castle's [`Siege`](crate::model::siege::Siege)
//! for who fights on which side, so the battlefield code (siege PvP, camps,
//! the restart points) needs no second copy. The registered clans are its
//! attackers; the owner joins as `Owner` while the siege runs, and never
//! reaches the database. Everything else is on [`Fort`](crate::model::fort::Fort).

pub(crate) mod console;
pub(crate) mod flags;
mod npcs;
mod owner;
mod registration;

use crate::db::{DbCommand, FortRow};
use crate::game_loop::clans::online_members;
use crate::game_loop::helpers::{is_gm, send_sm_to_player};
use crate::game_loop::siege;
use crate::model::fort::{CombatFlag, Fort, FortRole, STATE_UNDECIDED};
use crate::model::siege::{Siege, SiegeClanType};
use crate::model::ticks::ms_to_ticks;
use crate::network::server_packets::{SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

pub(crate) use npcs::{
    commander_was_hit, flagpole, killed_commander, reset_doors, respawn, schedule_respawn,
    set_flag_visible,
};
pub(crate) use owner::{decide_contract, fort_of, remove_owner, seconds_till_rebels, set_owner};
pub(crate) use registration::{
    Registration, clear_siege_clans, register, remove_attacker, remove_clan_everywhere,
};

const MINUTE_MS: i64 = 60_000;

/// What a [`ScheduledTask::Fort`] does. Each carries the number that
/// [`Fort::arm`] gave, or what else tells it is out of date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortTimer {
    /// `ScheduleStartSiegeTask(seconds)`.
    Countdown { seconds: i32, seq: u64 },
    /// `ScheduleEndSiegeTask`.
    End { seq: u64 },
    /// `ScheduleSiegeRestore`.
    Restore { seq: u64 },
    /// `ScheduleSuspiciousMerchantSpawn`.
    Merchant { seq: u64 },
    /// `FortUpdaterType.PERIODIC_UPDATE`.
    Update { seq: u64 },
    /// `FortUpdaterType.MAX_OWN_TIME`.
    MaxOwnTime { seq: u64 },
    /// `FortFunction.FunctionTask`, for the period ending at `due`.
    Function { func_type: i32, due: i64 },
    /// `Spawn`'s respawn of the decayed NPC `object_id`.
    Respawn {
        npc: crate::model::fort::FortNpc,
        object_id: i32,
    },
    /// The envoys of castles without a lord look again.
    Envoys { seq: u64 },
    /// `CastleAmbassador`'s `DESPAWN`.
    EnvoysLeave { seq: u64 },
}

pub(crate) fn schedule(world: &mut World, fort_id: i32, delay_ms: i64, timer: FortTimer) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms.max(0)),
        ScheduledTask::Fort { fort_id, timer },
    );
}

pub(crate) fn handle_timer(world: &mut World, fort_id: i32, timer: FortTimer) {
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    match timer {
        FortTimer::Countdown { seconds, seq } => {
            if fort.start_task == Some(seq) {
                countdown(world, fort_id, seconds, seq);
            }
        }
        FortTimer::End { seq } => {
            if fort.end_task == Some(seq) {
                end_siege(world, fort_id);
            }
        }
        FortTimer::Restore { seq } => {
            if fort.restore_task == Some(seq) {
                fort.restore_task = None;
                npcs::despawn(world, fort_id, |r| matches!(r, FortRole::Commander(_)));
                npcs::spawn_commanders(world, fort_id);
                npcs::reset_doors(world, fort_id);
                announce(
                    world,
                    fort_id,
                    sm_ids::THE_BARRACKS_FUNCTION_HAS_BEEN_RESTORED,
                    &[],
                );
            }
        }
        FortTimer::Merchant { seq } => {
            if fort.merchant_task == Some(seq) {
                fort.merchant_task = None;
                npcs::spawn_merchant(world, fort_id);
            }
        }
        FortTimer::Update { seq } => {
            if fort.owner_task == Some(seq) {
                owner::periodic_update(world, fort_id, seq);
            }
        }
        FortTimer::MaxOwnTime { seq } => {
            if fort.owner_task == Some(seq) {
                owner::check_max_own_time(world, fort_id, seq);
            }
        }
        FortTimer::Function { func_type, due } => {
            owner::function_period_ended(world, fort_id, func_type, due);
        }
        FortTimer::Respawn { npc, object_id } => respawn(world, npc, object_id),
        FortTimer::Envoys { seq } => {
            if fort.envoy_task == Some(seq) && fort.state == STATE_UNDECIDED {
                npcs::spawn_envoys(world, fort_id);
            }
        }
        FortTimer::EnvoysLeave { seq } => {
            if fort.envoy_task == Some(seq) {
                fort.envoy_task = None;
                // `DESPAWN`: an hour without an answer is a no.
                if fort.state == STATE_UNDECIDED {
                    let castle = fort.spawns.envoys.first().map_or(0, |e| e.1);
                    decide_contract(
                        world,
                        fort_id,
                        crate::model::fort::STATE_INDEPENDENT,
                        castle,
                    );
                }
                npcs::despawn(world, fort_id, |r| r == FortRole::Envoy);
            }
        }
    }
}

/// `FortManager.loadInstances`: what the fortresses have at boot, with their
/// owners, sieges and NPCs.
pub(crate) fn load(world: &mut World, forts: Vec<Fort>, clans: Vec<(i32, i32)>) {
    for mut fort in forts {
        let fort_id = fort.id;
        if !world.clans.contains_key(&fort.owner_id) {
            fort.owner_id = 0;
        }
        fort.flags = world
            .data
            .fort_siege
            .flags(&fort.name)
            .into_iter()
            .map(|(x, y, z)| CombatFlag {
                x,
                y,
                z,
                ..Default::default()
            })
            .collect();
        let mut siege = Siege::new(fort_id);
        for &(_, clan_id) in clans.iter().filter(|&&(id, _)| id == fort_id) {
            if world.clans.contains_key(&clan_id) {
                siege.add_clan(clan_id, SiegeClanType::Attacker);
            }
        }
        let owned = fort.owner_id != 0;
        let undecided = fort.state == STATE_UNDECIDED;
        world.sieges.insert(fort_id, siege);
        world.forts.insert(fort_id, fort);
        if owned {
            set_flag_visible(world, fort_id, true);
            owner::resume_functions(world, fort_id);
            owner::resume_updater(world, fort_id);
        }
        npcs::spawn_residents(world, fort_id);
        npcs::spawn_npc_commanders(world, fort_id);
        if owned && undecided {
            npcs::spawn_envoys(world, fort_id);
        }
        check_auto_task(world, fort_id);
    }
}

/// `FortSiege.checkAutoTask`: the siege or the merchant the last run left.
fn check_auto_task(world: &mut World, fort_id: i32) {
    let Some(date) = world.forts.get(&fort_id).map(|f| f.siege_date) else {
        return;
    };
    let delay = date - commons::util::now_millis();
    if delay < 0 {
        set_siege_date(world, fort_id, 0);
        clear_siege_clans(world, fort_id);
        npcs::spawn_merchant(world, fort_id);
        return;
    }
    if !world
        .sieges
        .get(&fort_id)
        .is_some_and(|s| s.has_attackers())
    {
        schedule_merchant(world, fort_id, delay);
        return;
    }
    if delay > 10 * MINUTE_MS {
        npcs::spawn_merchant(world, fort_id);
    }
    let seconds = [3600, 600, 300, 60]
        .into_iter()
        .find(|&s| delay > i64::from(s) * 1000)
        .unwrap_or(60);
    start_countdown(world, fort_id, seconds, delay - i64::from(seconds) * 1000);
}

fn schedule_merchant(world: &mut World, fort_id: i32, delay_ms: i64) {
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    let seq = fort.arm();
    fort.merchant_task = Some(seq);
    schedule(world, fort_id, delay_ms, FortTimer::Merchant { seq });
}

fn start_countdown(world: &mut World, fort_id: i32, seconds: i32, delay_ms: i64) {
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    let seq = fort.arm();
    fort.start_task = Some(seq);
    schedule(
        world,
        fort_id,
        delay_ms,
        FortTimer::Countdown { seconds, seq },
    );
}

/// `ScheduleStartSiegeTask.run`: say how long is left and wait for the next.
fn countdown(world: &mut World, fort_id: i32, seconds: i32, seq: u64) {
    if is_under_siege(world, fort_id) {
        return;
    }
    let next = match seconds {
        3600 => 600,
        600 => 300,
        300 => 60,
        60 => 30,
        30 => 10,
        10 => 5,
        5 => 1,
        1 => 0,
        _ => return start_siege(world, fort_id),
    };
    if seconds == 600 {
        npcs::despawn(world, fort_id, |r| r == FortRole::Merchant);
    }
    let (message, left) = if seconds >= 60 {
        (
            sm_ids::S1_MIN_UNTIL_THE_FORTRESS_BATTLE_STARTS,
            seconds / 60,
        )
    } else {
        (sm_ids::S1_SEC_UNTIL_THE_FORTRESS_BATTLE_STARTS, seconds)
    };
    if seconds < 3600 {
        announce(world, fort_id, message, &[SmParam::Int(left)]);
    }
    schedule(
        world,
        fort_id,
        i64::from(seconds - next) * 1000,
        FortTimer::Countdown { seconds: next, seq },
    );
}

/// `FortSiege.announceToPlayer`: the attackers and the owner.
pub(crate) fn announce(world: &World, fort_id: i32, message: i16, params: &[SmParam]) {
    let mut clans: Vec<i32> = world
        .sieges
        .get(&fort_id)
        .map(|s| s.clans.iter().map(|c| c.clan_id).collect())
        .unwrap_or_default();
    if let Some(owner) = world.forts.get(&fort_id).map(|f| f.owner_id)
        && owner != 0
        && !clans.contains(&owner)
    {
        clans.push(owner);
    }
    for clan in clans {
        for member in online_members(world, clan) {
            send_sm_to_player(world, member, message, params);
        }
    }
}

/// `setSiegeDate` + `saveSiegeDate`; 0 for none.
fn set_siege_date(world: &mut World, fort_id: i32, date: i64) {
    if let Some(fort) = world.forts.get_mut(&fort_id)
        && fort.siege_date != date
    {
        fort.siege_date = date;
        save(world, fort_id);
    }
}

/// `updateOwnerInDB`, `setFortState`, `saveFortVariables`, `saveSiegeDate`.
fn save(world: &World, fort_id: i32) {
    if let Some(f) = world.forts.get(&fort_id) {
        let _ = world.db.send(DbCommand::SaveFort(FortRow {
            id: f.id,
            siege_date: f.siege_date,
            last_owned_time: f.last_owned_time,
            owner_id: f.owner_id,
            state: f.state,
            castle_id: f.castle_id,
            supply_level: f.supply_level,
        }));
    }
}

/// The players standing on the fortress's battlefield (`SiegeZone`).
fn players_on_field(world: &World, fort_id: i32) -> Vec<i32> {
    world
        .in_game_player_oids()
        .filter(|&oid| {
            crate::game_loop::space::position::maybe_position(world, oid)
                .and_then(|p| world.data.zone_data.siege_fort_at(p.x, p.y, p.z))
                == Some(fort_id)
        })
        .collect()
}

/// `FortSiege.startSiege`. Without attackers only the countdown ends.
pub(crate) fn start_siege(world: &mut World, fort_id: i32) {
    if is_under_siege(world, fort_id) {
        return;
    }
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    let owner = fort.owner_id;
    // `//startfortsiege`: the merchant may still be there.
    if fort.start_task.take().is_some() {
        npcs::despawn(world, fort_id, |r| r == FortRole::Merchant);
    }
    let Some(siege) = world.sieges.get_mut(&fort_id).filter(|s| s.has_attackers()) else {
        return;
    };
    siege.in_progress = true;
    siege.first_owner_clan_id = owner;
    if owner != 0 {
        siege.add_clan(owner, SiegeClanType::Owner);
    }
    siege::update_player_siege_state_flags(world, fort_id, false);
    // `teleportPlayer(Attacker, TOWN)`.
    for player in players_on_field(world, fort_id) {
        let attacks = world.sieges.get(&fort_id).is_some_and(|s| {
            s.is_attacker(crate::game_loop::clans::clan_of_or_zero(world, player))
        });
        if attacks && !is_gm(world, player) {
            crate::game_loop::death::teleport_to_town(world, player, 0);
        }
    }
    npcs::despawn(world, fort_id, |r| r == FortRole::NpcCommander);
    npcs::spawn_commanders(world, fort_id);
    npcs::reset_doors(world, fort_id);
    npcs::spawn_guards(world, fort_id);
    set_flag_visible(world, fort_id, false);
    crate::game_loop::space::zones::refresh_siege_zone_for_all(world);

    let minutes = i64::from(world.data.fort_siege.siege_length);
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        let seq = fort.arm();
        fort.end_task = Some(seq);
        schedule(world, fort_id, minutes * MINUTE_MS, FortTimer::End { seq });
    }
    announce(
        world,
        fort_id,
        sm_ids::THE_FORTRESS_BATTLE_S1_HAS_BEGUN,
        &[SmParam::CastleName(fort_id)],
    );
    set_siege_date(world, fort_id, 0);
}

/// `FortSiege.endSiege`.
pub(crate) fn end_siege(world: &mut World, fort_id: i32) {
    if !is_under_siege(world, fort_id) {
        return;
    }
    flags::unspawn(world, fort_id);
    siege::update_player_siege_state_flags(world, fort_id, true);
    if let Some(siege) = world.sieges.get_mut(&fort_id) {
        siege.in_progress = false;
    }
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.end_task = None;
        fort.restore_task = None;
    }
    // `removeFlags`: the camps.
    siege::doors::despawn_siege_npcs(world, fort_id);
    let owner = world.forts.get(&fort_id).map_or(0, |f| f.owner_id);
    // `getZone().banishForeigners(ownerId)` while the zone is still live, so
    // the banished leave a combat zone (and are flagged for it)…
    for player in players_on_field(world, fort_id) {
        if owner == 0 || crate::game_loop::clans::clan_of_or_zero(world, player) != owner {
            crate::game_loop::death::teleport_to_town(world, player, 0);
            // `teleToLocation` → `revalidateZone(true)`.
            crate::game_loop::space::zones::refresh_siege_zone_flag(world, player);
        }
    }
    // …then `setActive(false)` + `updateZoneStatusForCharactersInside()`: the
    // owners who stay are told the combat zone is gone, with no flag.
    crate::game_loop::space::zones::deactivate_siege_zone_for_all(world);
    clear_siege_clans(world, fort_id);
    npcs::despawn(world, fort_id, |r| matches!(r, FortRole::Commander(_)));
    npcs::spawn_npc_commanders(world, fort_id);
    npcs::kill_guards(world, fort_id);
    npcs::reset_doors(world, fort_id);

    let delay = i64::from(world.data.fort_siege.merchant_respawn_delay) * MINUTE_MS;
    schedule_merchant(world, fort_id, delay);
    set_siege_date(world, fort_id, commons::util::now_millis() + delay);
    set_flag_visible(world, fort_id, owner != 0);
}

/// One clan's members stop being on a side of this siege.
fn leave_side(world: &mut World, fort_id: i32, clan_id: i32) {
    if let Some(siege) = world.sieges.get_mut(&fort_id) {
        siege.remove_clan(clan_id);
    }
    for member in online_members(world, clan_id) {
        if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&member)
        {
            p.siege_state = 0;
            p.siege_side = 0;
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, member);
        crate::game_loop::combat::pvp::broadcast_siege_relation(world, member);
    }
}

/// `FortSiege.isInProgress()`: the fort's entry in the shared siege map
/// (`World::sieges`, keyed by residence id) is running.
pub(crate) fn is_under_siege(world: &World, fort_id: i32) -> bool {
    world.sieges.get(&fort_id).is_some_and(|s| s.in_progress)
}
