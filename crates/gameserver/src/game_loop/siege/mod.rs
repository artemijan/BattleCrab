//! Castle siege lifecycle — Java `Siege.startSiege`/`endSiege`: the start (or
//! its cancellation for want of attackers), the end countdown
//! (`ScheduleEndSiegeTask`), and the end with its roster clear and the next
//! date.
//!
//! The battlefield lives here too: control/flame towers and the garrison or
//! mercenaries (`battlefield`), the siege zone and its PvP
//! (`zones::refresh_siege_zone_for_all`), siege flags, and the change of owner
//! (`capture`, `midVictory`).
//!
//! What is still deferred is narrow and marked at its own site.

mod battlefield;
pub(crate) mod capture;
pub(crate) mod doors;
mod mercenaries;
// Unlike the tick drivers in `game_loop/mod.rs`, this re-export is load-bearing:
// `game_loop::tests` is a **sibling** of `siege`, not a descendant, so it cannot
// name `siege::mercenaries` while that module is private. Deleting this line
// does not compile.
#[cfg(test)]
pub(crate) use mercenaries::clear_castle as clear_castle_mercenaries;
pub(crate) use mercenaries::handle_confirm as handle_mercenary_confirm;
pub(crate) use mercenaries::use_ticket as use_mercenary_ticket;
mod packets;
pub(crate) mod registration;
pub(crate) mod residence_info;
mod schedule;
pub(crate) mod side;
pub(crate) mod treasury;

use crate::db::DbCommand;
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::{is_dead, send_sm_to_player};
use crate::model::Player;
use crate::model::siege::SiegeClanType;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;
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
pub(crate) use doors::{attackable_door, damage_door, engrave, oust_all_players};
use doors::{despawn_siege_npcs, spawn_castle_doors, teleport_non_owners};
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

/// `Player.setFame`: every fame write is clamped to
/// `[0, MaxPersonalFamePoints]`.
///
/// The ceiling is **0** on this dist, which does not read as "no limit" — it
/// disables fame, because each award is clamped straight back to zero. The
/// port used to add the castle-zone award unclamped, so players banked fame
/// that Java would never have let them keep.
pub(crate) fn set_fame_clamped(world: &mut World, player_oid: i32, f: impl Fn(i32) -> i32) {
    let ceiling = world.cfg.character.max_personal_fame_points;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.fame = f(p.fame).clamp(0, ceiling.max(0));
    }
}

/// `Siege.startSiege`. With no attacker registered the siege is cancelled
/// instead (the admin path refuses that case before calling).
pub(crate) fn start_siege(world: &mut World, castle_id: i32, now: i64) {
    // The castle owner at start — `endSiege` compares against it (Java
    // `_firstOwnerClanId = _castle.getOwnerId()`).
    let first_owner = owner_clan_id(world, castle_id);
    let has_attackers = match world.sieges.get_mut(&castle_id) {
        Some(siege) if !siege.in_progress => {
            siege.first_owner_clan_id = first_owner;
            siege.has_attackers()
        }
        _ => return, // unknown castle or already in progress
    };
    // Nobody to fight: the siege is called off. An owned castle's clan is paid
    // the Blood Alliance a successful defence would have earned.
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
    // `loadSiegeClan()` — the owner heads the defending side.
    load_siege_clan(world, castle_id);

    // `updatePlayerSiegeStateFlags(false)` — every online member of a
    // registered clan learns which side they are on.
    update_player_siege_state_flags(world, castle_id, false);

    // `teleportPlayer(NotOwner, TOWN)` — Java clears the battlefield of
    // everyone but the owning clan at the bell, attackers included; they walk
    // back in and an attacker leader plants a headquarters
    // (`build_headquarters`) to respawn there instead of in town. Java does
    // this before the zone goes live, so the evicted leave a zone that is not
    // yet a combat zone: no message, no flag.
    teleport_non_owners(world, castle_id);

    // `_controlTowerCount = 0`, `spawnControlTower()` / `spawnFlameTower()`.
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.control_tower_count = 0;
    }
    battlefield::spawn_towers(world, castle_id);
    // `_castle.spawnDoor()` — close the castle gates at full HP for the battle.
    spawn_castle_doors(world, castle_id, false);
    // `spawnSiegeGuard()` — the garrison of an NPC castle, the posted
    // mercenaries of a player one.
    battlefield::spawn_siege_guards(world, castle_id);
    // `SiegeGuardManager.deleteTickets` — the tickets leave the ground; the
    // hired rows stay until the siege ends.
    mercenaries::delete_tickets(world, castle_id);

    // `_castle.getZone().setActive(true)` + `updateZoneStatusForCharacters
    // Inside`: those left standing in the zone gain the in-siege crown
    // (UserInfo 0x80) + attackable icon.
    super::space::zones::refresh_siege_zone_for_all(world);

    // Java `ScheduleEndSiegeTask`, first run one second in. The end date is
    // kept as the tick it falls on, so the countdown runs on the loop's clock.
    let length_ms = i64::from(world.data.siege_settings.siege_length) * 60 * 1000;
    let end_tick = world.tick + crate::model::ticks::ms_to_ticks(length_ms);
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

    // "The <castle> siege has started.", to everyone.
    broadcast_sm(world, sm_ids::THE_S1_SIEGE_HAS_STARTED, castle_id);
    // `ON_CASTLE_SIEGE_START`: the siege daily mission.
    crate::game_loop::clans::mission::on_siege_start(world, castle_id);
    (world.script_hooks.on_siege_start)(world, castle_id);

    // The control-tower consequences are both live now: the guardian-tower
    // resurrection refusal (`death::revive_request`) and the mass
    // gatekeeper's 8-minute evacuation delay once the towers are gone.
}

/// One hop of `Siege.ScheduleEndSiegeTask` (the scheduled firing). A hop armed
/// for an earlier siege of the castle carries a stale `end_tick` and stops.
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

/// `ScheduleEndSiegeTask.run` at tick `now`: warn both sides how long is
/// left, re-arm for the next rung, or end the siege.
pub(crate) fn run_end_task(world: &mut World, castle_id: i32, now: u64) {
    let Some(end_tick) = world
        .sieges
        .get(&castle_id)
        .filter(|s| s.in_progress)
        .map(|s| s.siege_end_tick)
    else {
        return;
    };
    let remaining = (end_tick as i64 - now as i64) * 100;
    let minutes = SmParam::Int((remaining / 60_000) as i32);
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
        let seconds = SmParam::Int((remaining / 1000) as i32);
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

/// `Siege.announceToPlayer(message, true)`: every online member of the
/// defending clans (owner first), then of the attacking ones.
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

/// Java `Siege.loadSiegeClan()`'s owner line: the castle owner heads the
/// defender list as `OWNER` on every load. The port keeps the roster in
/// memory, so a load only has to put the current owner on it (and drop a
/// stale one).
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
            crate::model::siege::SiegeClan {
                clan_id: owner,
                kind: SiegeClanType::Owner,
            },
        );
    }
}

/// Java `Siege.clearSiegeClan()`: the castle's whole roster goes, in memory
/// and in `siege_clans`, together with every row the owning clan holds at any
/// castle.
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
        for (&id, siege) in world.sieges.iter_mut() {
            if !crate::data::zone_data::is_fort(id) {
                siege.remove_clan(owner);
            }
        }
    }
}

/// `removeFlags()`: every headquarters of the siege comes down.
fn remove_flags(world: &mut World, castle_id: i32) {
    let flags = world
        .sieges
        .get_mut(&castle_id)
        .map(|s| std::mem::take(&mut s.flags))
        .unwrap_or_default();
    for (_, oid) in flags {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.retain(|&o| o != oid);
            siege.flag_quiet_until.remove(&oid);
        }
    }
}

/// Port of `Siege.updatePlayerSiegeStateFlags(clear)`: stamp (or wipe) the
/// per-member siege side on every **online** member of every registered clan,
/// then re-push their appearance so nearby clients recolour them.
///
/// The side is a *clan* property projected onto its members, and it is
/// deliberately **not** "is standing in the siege zone": a registered attacker
/// carries state 1 wherever they are, which is what makes two attacker clans
/// unable to fight each other anywhere on the map for the duration.
///
/// The zone's *fame task* is separate — see [`arm_fame_task`], which
/// `zones::revalidate_zone` drives off siege-zone entry the way Java drives it
/// off `SiegeZone.onEnter`.
/// `SiegeZone.onEnter` → `player.startFameTask(fameFrequency * 1000,
/// fameAmount)`, and `onExit` → `stopFameTask()`.
///
/// Java holds a cancellable `ScheduledFuture` per player. This scheduler has no
/// cancel, so the task instead **re-arms itself** only while the player still
/// qualifies: leaving the zone, unregistering, or logging out for good simply
/// means the next firing does not schedule another. `siege_fame_armed` is what
/// keeps a second task from being armed while one is already running — without
/// it, every zone revalidation inside the zone would stack another earner.
///
/// Inert on this dist, where `CastleZoneFameAquirePoints = 0`: Java arms the
/// task on `giveFame() && frequency > 0` — the *amount* is not part of that
/// gate — so a 0 amount still runs the task and pays nothing. Ported as
/// written rather than short-circuited, because an operator raising the amount
/// should get the behaviour without a code change.
pub(crate) fn arm_fame_task(world: &mut World, player_oid: i32) {
    // `Player.startFameTask`: nothing with `EnableFameSystem` off, nor below
    // level 40 or before the second class transfer (`getPlayerClass().level()
    // < 2`).
    let qualifies = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.level >= 40 && crate::model::class_names::class_level(p.class_id) >= 2);
    if !world.cfg.character.enable_fame_system || !qualifies {
        return;
    }
    let (frequency, _) = fame_rules(world, player_oid);
    if frequency <= 0 || world.siege_fame_armed.contains_key(&player_oid) {
        return;
    }
    let seq = world.next_decay_task_seq();
    world.siege_fame_armed.insert(player_oid, seq);
    let delay = frequency as u64 * 10;
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::SiegeFame { player_oid, seq },
    );
}

/// `getFameFrequency()` (seconds) and `getFameAmount()` of the siege the
/// player stands in.
fn fame_rules(world: &World, player_oid: i32) -> (i32, i32) {
    let cfg = &world.cfg.character;
    let at_fort =
        pvp::active_siege_residence(world, player_oid).is_some_and(crate::data::zone_data::is_fort);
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

/// One firing of the fame task: pay, then decide whether there is a next one.
///
/// The three refusals are Java's `FameTask.run`, in Java's order. Note the
/// first two only skip *this* payment — Java's task keeps ticking for a corpse
/// in the zone and pays again once it stands up — while leaving the zone is
/// what actually ends it.
pub(crate) fn handle_siege_fame(world: &mut World, player_oid: i32, seq: u64) {
    // A cancelled `_fameTask`: the chain was stopped at logout (and maybe a
    // new one armed by the next session's zone entry).
    if world.siege_fame_armed.get(&player_oid) != Some(&seq) {
        return;
    }
    if !crate::game_loop::combat::pvp::is_in_siege(world, player_oid) {
        // `stopFameTask()`: out of the zone, or no longer a participant.
        world.siege_fame_armed.remove(&player_oid);
        return;
    }
    let (frequency, amount) = fame_rules(world, player_oid);
    let dead = is_dead(world, player_oid);
    let detached = crate::game_loop::helpers::client_for_player(world, player_oid).is_none();
    let paid = !(dead && !world.cfg.character.fame_for_dead_players)
        && !(detached && !world.cfg.offline_trade.fame);
    if paid {
        set_fame_clamped(world, player_oid, |cur| cur + amount);
        send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_ACQUIRED_S1_FAME,
            &[SmParam::Int(amount)],
        );
        // `updateUserInfo()`: the player's own UserInfo, no CharInfo around.
        crate::game_loop::character::player_info::send_user_info(world, player_oid);
    }
    // Still in the zone, so it keeps ticking either way.
    let delay = frequency.max(1) as u64 * 10;
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::SiegeFame { player_oid, seq },
    );
}

pub(crate) fn update_player_siege_state_flags(world: &mut World, castle_id: i32, clear: bool) {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return;
    };
    // (clan_id, side) for every clan with a side — owner/defender = 2,
    // attacker = 1. Pending defenders have no side, as in Java.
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
    // `member.updateUserInfo()` + the `RelationChanged` sweep: the port's
    // `broadcast_user_info` carries both (UserInfo to self, CharInfo to the
    // neighbours), and the relation refresh rides the same path.
    for member in touched {
        super::character::player_info::broadcast_user_info(world, member);
        pvp::broadcast_siege_relation(world, member);
    }
}

/// `Siege.endSiege` — announce the finish, declare the winner (or a draw), and
/// clear the battlefield.
/// `Castle.updateClansReputation` — the siege's reputation settlement, run
/// once as the siege closes.
///
/// Three outcomes, and the middle one is the easy one to get wrong: the captor
/// gains `TakeCastlePoints` **capped by what the former owner actually had**
/// (Java's `min(TAKE_CASTLE_POINTS, maxreward)`, where `maxreward` is the
/// former owner's score *before* it is docked), so taking a castle off a
/// bankrupt clan pays nothing. A castle with no former owner pays the full
/// amount uncapped, and a successful defence pays `CastleDefendedPoints`.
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
        // `_formerOwner == null` — an unowned castle taken: the captor gets the
        // full amount with no cap.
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
        // Held it, or nobody took it: Java's `else` branch is "the owner is the
        // former owner", which covers the draw too.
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
        _ => return, // unknown castle or not in progress
    };

    broadcast_sm(world, sm_ids::THE_S1_SIEGE_HAS_FINISHED, castle_id);

    // The winner is whoever owns the castle at the end (an attacker only owns it
    // if they captured it mid-siege via `capture`).
    let owner = world
        .clans
        .values()
        .find(|c| c.castle_id == castle_id)
        .map(|c| (c.id, c.name.clone()));
    let owner_id = owner.as_ref().map(|(id, _)| *id);
    match owner {
        Some((owner_id, owner_name)) => {
            // "Clan <owner> is victorious over <castle>'s castle siege!"
            let pkt = server_packets::system_message_with(
                sm_ids::CLAN_S1_IS_VICTORIOUS_OVER_S2_S_CASTLE_SIEGE,
                &[SmParam::Text(owner_name), SmParam::CastleName(castle_id)],
            );
            world.broadcast_to_all_online(&pkt);
            // Java: owner unchanged (`clan.getId() == _firstOwnerClanId`) → the
            // defenders held → blood-alliance reward; owner changed → an attacker
            // captured it → the castle's mercenary ticket count is cleared.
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

    // `clan.clearSiegeKills()` + `clearSiegeDeaths()` over both rosters — the
    // only place the counters reset. A clan that only passed through the
    // field, or one counting from another siege, keeps its numbers.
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

    // `_castle.updateClansReputation()`.
    update_clans_reputation(world, first_owner, owner_id);
    // `removeFlags()` — before anyone is sent away.
    remove_flags(world, castle_id);

    // `ON_CASTLE_SIEGE_FINISH`, heard by 10825 while everyone who fought is
    // still on the field (F237: Java sends the losers off first).
    let fighters: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| doors::on_battlefield(world, oid, castle_id))
        .collect();
    for fighter in fighters {
        crate::game_loop::quests::notify_castle_siege_finish(world, fighter);
    }

    // `teleportPlayer(NotOwner, TOWN)` — clear the battlefield while the zone
    // is still live, so those sent off leave a combat zone (and are flagged
    // for it, as in Java); the owning clan stays where it stands.
    teleport_non_owners(world, castle_id);

    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.in_progress = false;
    }
    // Java `updatePlayerSiegeStateFlags(true)`: the siege is over, so clear the
    // side off every registered clan's members. Runs while the roster still
    // names the clans that fought.
    update_player_siege_state_flags(world, castle_id, true);
    // `endSiege` walks both rosters calling `checkItemRestriction()` on every
    // online member: the siege that let a `<cond SiegeZone>` item be worn has
    // just stopped being one.
    for member in registered_online_members(world, castle_id) {
        crate::game_loop::items::check_item_restriction(world, member);
    }
    // `saveCastleSiege()` — the next date, the owner's hour-picking window,
    // a fresh start chain — then `clearSiegeClan()`.
    schedule::save_castle_siege(world, castle_id, now);
    clear_siege_clan(world, castle_id);
    // `removeTowers()`, `unspawnSiegeGuard`, and for an owned castle
    // `removeSiegeGuards` — the mercenaries are spent.
    battlefield::remove_towers(world, castle_id);
    battlefield::unspawn_siege_guards(world, castle_id);
    if owner_clan_id(world, castle_id) > 0 {
        mercenaries::clear_castle(world, castle_id);
    }
    // Anything else still standing on the battlefield.
    despawn_siege_npcs(world, castle_id);
    // `_castle.spawnDoor()` — restore the gates to full HP + closed.
    spawn_castle_doors(world, castle_id, false);
    // `_castle.setFirstMidVictory(false)`.
    if let Some(c) = world.castle_mut(castle_id) {
        c.first_mid_victory = false;
    }
    // `getZone().setActive(false)` + `updateZoneStatusForCharactersInside()`:
    // whoever is still inside (the owning clan) is told they left a combat
    // zone, and — unlike walking out of a live one — is not flagged for it.
    super::space::zones::deactivate_siege_zone_for_all(world);
    (world.script_hooks.on_siege_finish)(world, castle_id);
}

/// The clan id owning `castle_id` (0 = NPC/none).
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

/// Broadcast `SystemMessage(id, castleName = castle_id)` to every online player.
fn broadcast_sm(world: &World, message_id: i16, castle_id: i32) {
    let pkt = server_packets::system_message_with(message_id, &[SmParam::CastleName(castle_id)]);
    world.broadcast_to_all_online(&pkt);
}

/// Every online member of every clan registered on `castle_id`'s siege — the
/// attacker and defender loops `Siege.endSiege` runs back to back.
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

/// `EnterWorld`'s sieges: whoever logs in during one is on their clan's side.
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

/// `EnterWorld`'s last look: a combat flag does not survive a relog, and only
/// a defender may wake up on a battlefield.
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
