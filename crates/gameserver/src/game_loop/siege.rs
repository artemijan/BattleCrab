mod battlefield;
pub(crate) mod capture;
pub(crate) mod doors;
mod mercenaries;
pub(crate) use mercenaries::handle_confirm as handle_mercenary_confirm;
pub(crate) use mercenaries::use_ticket as use_mercenary_ticket;
mod packets;
pub(crate) mod registration;
pub(crate) mod residence_info;
mod schedule;
pub(crate) mod side;
pub(crate) mod treasury;

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::{is_dead, send_sm_to_player};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
#[cfg(test)]
pub(crate) use battlefield::spawn_towers as spawn_towers_for_test;
pub(crate) use battlefield::{
    active_siege_guard_residence, active_siege_residence_at, attackable_siege_flag,
    attackable_siege_guard, attackable_siege_tower, defender_refuses_hate, flame_tower_gone,
    is_siege_defender, is_siege_flag, killed_control_tower, killed_siege_flag, place_siege_flag,
    respawn_guard, schedule_guard_respawn, siege_flag_was_hit, siege_tower_can_be_attacked,
};
pub(crate) use capture::capture;
use capture::{
    increase_blood_alliance, record_castle_taken_for_nobles, reset_castle_ticket_count,
    teleport_all_to_town,
};
use commons::number::ToNumber;
use data::model::Player;
use data::model::siege::SiegeClanType;
use db::DbCommand;
pub(crate) use doors::{attackable_door, damage_door, engrave, oust_all_players};
use doors::{despawn_siege_npcs, spawn_castle_doors, teleport_non_owners};
use network::server_packets::{self, SmParam, sm_ids};
pub(crate) use packets::{
    handle_request_confirm_siege_waiting_list, handle_request_join_siege,
    handle_request_set_castle_siege_time, handle_request_siege_attacker_list,
    handle_request_siege_defender_list, list_register_clan,
};
#[cfg(test)]
pub(crate) use registration::check_can_register;
pub(crate) use registration::{
    RegisterOutcome, approve_defender, is_registration_over, register, remove_registration,
};
use schedule::can_pick_siege_time;
pub(crate) use schedule::effective_siege_millis;
#[cfg(test)]
pub(crate) use schedule::next_siege_date;
#[cfg(test)]
pub(crate) use schedule::run_auto_task;
#[cfg(test)]
pub(crate) use schedule::start_auto_task;
pub(crate) use schedule::{handle_scheduled_siege_start, next_siege_millis, schedule_all_at_boot};

pub(crate) fn is_attacking(world: &World, castle_id: i32, clan_id: i32) -> bool {
    let siege = world.sieges.get(&castle_id);
    siege.is_some_and(|s| s.in_progress && s.is_attacker(clan_id))
}

/// Fame is clamped to `[0, MaxPersonalFamePoints]`; a ceiling of 0 disables
/// fame, it does not mean "no limit".
pub(crate) fn set_fame_clamped(world: &mut World, player_oid: i32, f: impl Fn(i32) -> i32) {
    let ceiling = world.cfg.character.max_personal_fame_points;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.fame = f(p.fame).clamp(0, ceiling.max(0));
    }
}

pub(crate) fn start_siege(world: &mut World, castle_id: i32, now: i64) {
    let first_owner = owner_clan_id(world, castle_id);
    let has_attackers = match world.sieges.get_mut(&castle_id) {
        Some(siege) if !siege.in_progress => {
            siege.first_owner_clan_id = first_owner;
            siege.has_attackers()
        }
        _ => return,
    };
    if !has_attackers {
        let message = if first_owner <= 0 {
            sm_ids::THE_SIEGE_OF_S1_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_INTEREST
        } else {
            increase_blood_alliance(world, first_owner);
            sm_ids::S1_S_SIEGE_WAS_CANCELED_BECAUSE_THERE_WERE_NO_CLANS_THAT_PARTICIPATED
        };
        broadcast_sm(world, message, castle_id);
        schedule::save_castle_siege(world, castle_id, now);
        return;
    }
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.in_progress = true;
    }
    load_siege_clan(world, castle_id);

    update_player_siege_state_flags(world, castle_id, false);

    // Evict before the zone goes live, so those sent away get no combat-zone
    // message or flag.
    teleport_non_owners(world, castle_id);

    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.control_tower_count = 0;
    }
    battlefield::spawn_towers(world, castle_id);
    spawn_castle_doors(world, castle_id, false);
    battlefield::spawn_siege_guards(world, castle_id);
    mercenaries::delete_tickets(world, castle_id);

    super::space::zones::refresh_siege_zone_for_all(world);

    let length_ms = i64::from(world.data.siege_settings.siege_length) * 60 * 1000;
    let end_tick = world.tick + data::model::ticks::ms_to_ticks(length_ms);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.siege_end_tick = end_tick;
    }
    crate::game_loop::time::schedule_in_ms(
        world,
        1000,
        ScheduledTask::SiegeEnd {
            castle_id,
            end_tick,
        },
    );

    broadcast_sm(world, sm_ids::THE_S1_SIEGE_HAS_STARTED, castle_id);
    crate::game_loop::clans::mission::on_siege_start(world, castle_id);
    (world.script_hooks.on_siege_start)(world, castle_id);
}

/// A hop armed for an earlier siege of the castle carries a stale `end_tick`
/// and stops.
pub(crate) fn handle_siege_end_task(world: &mut World, castle_id: i32, end_tick: u64) {
    if !world
        .sieges
        .get(&castle_id)
        .is_some_and(|s| s.in_progress && s.siege_end_tick == end_tick)
    {
        return;
    }
    run_end_task(world, castle_id, world.tick);
}

pub(crate) fn run_end_task(world: &mut World, castle_id: i32, now: u64) {
    let Some(end_tick) = world
        .sieges
        .get(&castle_id)
        .filter(|s| s.in_progress)
        .map(|s| s.siege_end_tick)
    else {
        return;
    };
    let remaining = (end_tick.to_i64() - now.to_i64()) * 100;
    let minutes = SmParam::Int((remaining / 60_000).to_i32());
    let (message, param, next_rung) = if remaining > 3_600_000 {
        (
            sm_ids::S1_HR_UNTIL_CASTLE_SIEGE_CONCLUSION,
            SmParam::Int(2),
            3_600_000,
        )
    } else if remaining > 600_000 {
        (
            sm_ids::S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION,
            minutes,
            600_000,
        )
    } else if remaining > 300_000 {
        (
            sm_ids::S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION,
            minutes,
            300_000,
        )
    } else if remaining > 10_000 {
        (
            sm_ids::S1_MIN_UNTIL_CASTLE_SIEGE_CONCLUSION,
            minutes,
            10_000,
        )
    } else if remaining > 0 {
        let seconds = SmParam::Int((remaining / 1000).to_i32());
        (sm_ids::THIS_CASTLE_SIEGE_WILL_END_IN_S1_SEC, seconds, 0)
    } else {
        end_siege(world, castle_id);
        return;
    };
    let pkt = server_packets::system_message_with(message, &[param]);
    announce_to_both_sides(world, castle_id, &pkt);
    crate::game_loop::time::schedule_in_ms(
        world,
        remaining - next_rung,
        ScheduledTask::SiegeEnd {
            castle_id,
            end_tick,
        },
    );
}

fn announce_to_both_sides(world: &World, castle_id: i32, pkt: &[u8]) {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return;
    };
    let defenders = siege.clans.iter().filter(|c| siege.side_of(c.clan_id) == 2);
    let attackers = siege.clans.iter().filter(|c| siege.side_of(c.clan_id) == 1);
    for c in defenders.chain(attackers) {
        for member in super::clans::online_members(world, c.clan_id) {
            crate::game_loop::helpers::send_to_player(world, member, pkt.to_vec());
        }
    }
}

pub(crate) fn load_siege_clan(world: &mut World, castle_id: i32) {
    let owner = owner_clan_id(world, castle_id);
    let Some(siege) = world.sieges.get_mut(&castle_id) else {
        return;
    };
    siege
        .clans
        .retain(|c| c.kind != SiegeClanType::Owner && (owner <= 0 || c.clan_id != owner));
    if owner > 0 {
        siege.clans.insert(
            0,
            data::model::siege::SiegeClan {
                clan_id: owner,
                kind: SiegeClanType::Owner,
            },
        );
    }
}

fn clear_siege_clan(world: &mut World, castle_id: i32) {
    let owner = owner_clan_id(world, castle_id);
    let _ = world.db.send(DbCommand::ClearSiegeClans {
        castle_id,
        owner_clan_id: owner,
    });
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.clans.clear();
    }
    if owner > 0 {
        for (&id, siege) in &mut world.sieges {
            if !data::zone_data::is_fort(id) {
                siege.remove_clan(owner);
            }
        }
    }
}

fn remove_flags(world: &mut World, castle_id: i32) {
    let flags = world
        .sieges
        .get_mut(&castle_id)
        .map_or_default(|s| std::mem::take(&mut s.flags));
    for (_, oid) in flags {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.retain(|&o| o != oid);
            siege.flag_quiet_until.remove(&oid);
        }
    }
}

/// The side belongs to the clan's members wherever they are, not only inside
/// the siege zone.
pub(crate) fn arm_fame_task(world: &mut World, player_oid: i32) {
    let qualifies = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.level >= 40 && data::model::class_names::class_level(p.class_id) >= 2);
    if !world.cfg.character.enable_fame_system || !qualifies {
        return;
    }
    let (frequency, _) = fame_rules(world, player_oid);
    if frequency <= 0 || world.siege_fame_armed.contains_key(&player_oid) {
        return;
    }
    let seq = world.next_decay_task_seq();
    world.siege_fame_armed.insert(player_oid, seq);
    let delay = frequency.to_u64() * 10;
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::SiegeFame { player_oid, seq },
    );
}

fn fame_rules(world: &World, player_oid: i32) -> (i32, i32) {
    let cfg = &world.cfg.character;
    let at_fort =
        pvp::active_siege_residence(world, player_oid).is_some_and(data::zone_data::is_fort);
    if at_fort {
        (
            cfg.fortress_zone_fame_task_frequency,
            cfg.fortress_zone_fame_acquire_points,
        )
    } else {
        (
            cfg.castle_zone_fame_task_frequency,
            cfg.castle_zone_fame_acquire_points,
        )
    }
}

/// The scheduler has no cancel: the task re-arms only while the player
/// qualifies, and `siege_fame_armed` prevents a second chain.
pub(crate) fn handle_siege_fame(world: &mut World, player_oid: i32, seq: u64) {
    // A stale `seq` is a chain stopped at logout.
    if world.siege_fame_armed.get(&player_oid) != Some(&seq) {
        return;
    }
    if !crate::game_loop::combat::pvp::is_in_siege(world, player_oid) {
        world.siege_fame_armed.remove(&player_oid);
        return;
    }
    let (frequency, amount) = fame_rules(world, player_oid);
    let dead = is_dead(world, player_oid);
    let detached = crate::game_loop::helpers::client_for_player(world, player_oid).is_none();
    let paid = (world.cfg.offline_trade.fame || !detached)
        && (world.cfg.character.fame_for_dead_players || !dead);
    if paid {
        set_fame_clamped(world, player_oid, |cur| cur.saturating_add(amount));
        send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_ACQUIRED_S1_FAME,
            &[SmParam::Int(amount)],
        );
        crate::game_loop::character::player_info::send_user_info(world, player_oid);
    }
    let delay = frequency.max(1).to_u64() * 10;
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::SiegeFame { player_oid, seq },
    );
}

pub(crate) fn update_player_siege_state_flags(world: &mut World, castle_id: i32, clear: bool) {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return;
    };
    let sides: Vec<(i32, u8)> = siege
        .clans
        .iter()
        .map(|c| (c.clan_id, siege.side_of(c.clan_id)))
        .filter(|&(_, side)| side != 0)
        .collect();
    let mut touched = Vec::new();
    for (clan_id, side) in sides {
        for member in super::clans::online_members(world, clan_id) {
            if let Some(p) = world.objects.get_component_mut::<Player>(&member) {
                p.siege_state = if clear { 0 } else { side };
                p.siege_side = if clear { 0 } else { castle_id };
            }
            touched.push(member);
        }
    }
    for member in touched {
        super::character::player_info::broadcast_user_info(world, member);
        pvp::broadcast_siege_relation(world, member);
    }
}

/// A captor gains `TakeCastlePoints` capped by the former owner's score before
/// it is docked; a castle with no owner pays in full.
fn update_clans_reputation(world: &mut World, former_owner: i32, new_owner: Option<i32>) {
    let f = &world.cfg.feature;
    let (take, defended, loose) = (
        f.take_castle_points,
        f.castle_defended_points,
        f.loose_castle_points,
    );
    let won = |world: &World, clan_id: i32, points: i32| {
        let pkt = server_packets::system_message_with(
            sm_ids::SINCE_YOUR_CLAN_EMERGED_VICTORIOUS_FROM_THE_SIEGE_S1_POINT_S_HAVE_BEEN_ADDED_TO_YOUR_CLAN_REPUTATION,
            &[SmParam::Int(points)],
        );
        crate::game_loop::clans::broadcast_to_clan(world, clan_id, &pkt);
    };
    if former_owner == 0 {
        if let Some(new) = new_owner {
            crate::game_loop::clans::add_clan_reputation(world, new, take);
            won(world, new, take);
        }
        return;
    }
    match new_owner {
        Some(new) if new != former_owner => {
            let max_reward = world
                .clans
                .get(&former_owner)
                .map_or(0, |c| c.reputation_score)
                .max(0);
            crate::game_loop::clans::add_clan_reputation(world, former_owner, -loose);
            let gained = take.min(max_reward);
            crate::game_loop::clans::add_clan_reputation(world, new, gained);
            won(world, new, gained);
            let lost = server_packets::system_message_with(
                sm_ids::SINCE_YOUR_CLAN_WAS_DEFEATED_IN_A_SIEGE_S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_YOUR_CLAN_REPUTATION_AND_GIVEN_TO_THE_OPPOSING_CLAN,
                &[SmParam::Int(loose)],
            );
            crate::game_loop::clans::broadcast_to_clan(world, former_owner, &lost);
        }
        _ => {
            crate::game_loop::clans::add_clan_reputation(world, former_owner, defended);
            won(world, former_owner, defended);
        }
    }
}

pub(crate) fn end_siege(world: &mut World, castle_id: i32) {
    let now = commons::util::now_millis();
    let first_owner = match world.sieges.get(&castle_id) {
        Some(siege) if siege.in_progress => siege.first_owner_clan_id,
        _ => return,
    };

    broadcast_sm(world, sm_ids::THE_S1_SIEGE_HAS_FINISHED, castle_id);

    let owner = world
        .clans
        .values()
        .find(|c| c.castle_id == castle_id)
        .map(|c| (c.id, c.name.clone()));
    let owner_id = owner.as_ref().map(|(id, _)| *id);
    match owner {
        Some((owner_id, owner_name)) => {
            let pkt = server_packets::system_message_with(
                sm_ids::CLAN_S1_IS_VICTORIOUS_OVER_S2_S_CASTLE_SIEGE,
                &[SmParam::Text(owner_name), SmParam::CastleName(castle_id)],
            );
            world.broadcast_to_all_online(&pkt);
            if owner_id == first_owner {
                increase_blood_alliance(world, owner_id);
            } else {
                reset_castle_ticket_count(world, castle_id);
                record_castle_taken_for_nobles(world, owner_id, castle_id);
            }
        }
        None => {
            broadcast_sm(
                world,
                sm_ids::THE_SIEGE_OF_S1_HAS_ENDED_IN_A_DRAW,
                castle_id,
            );
        }
    }

    let fought: Vec<i32> = world
        .sieges
        .get(&castle_id)
        .into_iter()
        .flat_map(|siege| siege.clans.iter())
        .filter(|c| c.kind != SiegeClanType::DefenderPending)
        .map(|c| c.clan_id)
        .collect();
    for clan_id in fought {
        world.siege_kill_counts.remove(&clan_id);
    }

    update_clans_reputation(world, first_owner, owner_id);
    // Flags come down before anyone is sent away.
    remove_flags(world, castle_id);

    // Fires while everyone who fought is still on the field.
    let fighters: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| doors::on_battlefield(world, oid, castle_id))
        .collect();
    for fighter in fighters {
        crate::game_loop::quests::notify_castle_siege_finish(world, fighter);
    }

    // Sent off while the zone is still live, so they leave a combat zone and
    // are flagged for it.
    teleport_non_owners(world, castle_id);

    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.in_progress = false;
    }
    // Runs while the roster still names the clans that fought.
    update_player_siege_state_flags(world, castle_id, true);
    for member in registered_online_members(world, castle_id) {
        crate::game_loop::items::check_item_restriction(world, member);
    }
    schedule::save_castle_siege(world, castle_id, now);
    clear_siege_clan(world, castle_id);
    battlefield::remove_towers(world, castle_id);
    battlefield::unspawn_siege_guards(world, castle_id);
    if owner_clan_id(world, castle_id) > 0 {
        mercenaries::clear_castle(world, castle_id);
    }
    despawn_siege_npcs(world, castle_id);
    spawn_castle_doors(world, castle_id, false);
    if let Some(c) = world.castle_mut(castle_id) {
        c.first_mid_victory = false;
    }
    super::space::zones::deactivate_siege_zone_for_all(world);
    (world.script_hooks.on_siege_finish)(world, castle_id);
}

fn owner_clan_id(world: &World, castle_id: i32) -> i32 {
    owner_clan_id_opt(world, castle_id).unwrap_or(0)
}

pub(crate) fn owner_clan_id_opt(world: &World, castle_id: i32) -> Option<i32> {
    world
        .clans
        .values()
        .find(|c| c.castle_id == castle_id)
        .map(|c| c.id)
}

fn broadcast_sm(world: &World, message_id: i16, castle_id: i32) {
    let pkt = server_packets::system_message_with(message_id, &[SmParam::CastleName(castle_id)]);
    world.broadcast_to_all_online(&pkt);
}

fn registered_online_members(world: &World, castle_id: i32) -> Vec<i32> {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return Vec::new();
    };
    let clan_ids: Vec<i32> = siege.clans.iter().map(|c| c.clan_id).collect();
    clan_ids
        .into_iter()
        .flat_map(|clan_id| super::clans::online_members(world, clan_id))
        .collect()
}

pub(crate) fn set_side_on_login(world: &mut World, player_oid: i32) {
    let clan_id = super::clans::clan_of_or_zero(world, player_oid);
    let side = world
        .sieges
        .values()
        .filter(|s| s.in_progress && clan_id != 0)
        .map(|s| (s.side_of(clan_id), s.castle_id))
        .filter(|&(side, _)| side != 0)
        .last();
    if let Some((side, residence)) = side
        && let Some(p) = world.objects.get_component_mut::<Player>(&player_oid)
    {
        p.siege_state = side;
        p.siege_side = residence;
    }
}

pub(crate) fn leave_battlefield_on_login(world: &mut World, player_oid: i32) {
    crate::game_loop::fort::flags::drop_flag(world, player_oid);
    let defends = pvp::is_in_siege(world, player_oid)
        && world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| p.siege_state >= 2);
    if pvp::active_siege_residence(world, player_oid).is_some()
        && !defends
        && !crate::game_loop::helpers::is_gm(world, player_oid)
    {
        crate::game_loop::death::teleport_to_town(world, player_oid, 0);
    }
}
