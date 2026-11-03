//! The Essence time-limited hunting zones: the zone window
//! (`clientpackets/huntingzones`), `TimedHuntingZone.onEnter`/`onExit`, the
//! minute countdown (`Player.startTimedHuntingZone`), the corpse clock and
//! `DailyResetManager`'s resets.
//!
//! The player's state is four variables: `LAST_HUNTING_ZONE_ID` (the zone
//! they entered, 0 or absent outside), and per zone the entry stamp, the time
//! left in milliseconds and the refill pool in seconds.
//!
//! The instanced zones (`instanceId > 0`) are entered through the
//! `TimedHunting` script's `ENTER` event, a solo zone by `enterInstance`.
//! Only the Training Zone (228) is open so far: the Transcendent and
//! Ironheart re-entries run the script's wave event, and Kelbim's and Pagan
//! Temple's shared instances are their managers' — those requests are
//! ignored before anything is charged.

use crate::data::timed_hunting_zone_data::TimedHuntingZone;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::helpers::{
    self, player_var, player_var_int, send_message, send_sm_bare_to_client, send_sm_bare_to_player,
    send_sm_to_player, send_to_player, set_player_var, unset_player_var,
};
use crate::model::components::player::{
    HUNTING_ZONE_ENTRY, HUNTING_ZONE_REMAIN_REFILL, HUNTING_ZONE_TIME, LAST_HUNTING_ZONE_ID,
    TimedHuntingCorpse, TimedHuntingTask,
};
use crate::model::components::space::ZoneFlags;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;
use commons::network::PacketReader;

/// A minute: the countdown's beat.
const MINUTE_TICKS: u64 = 600;
/// `DecayTaskManager`'s 600 s for a corpse in a timed zone.
const DECAY_TICKS: u64 = 6000;
/// `ExTimedHuntingZoneLeave`'s 3 s before the exit packet.
const EXIT_DELAY_TICKS: u64 = 30;
/// `GlobalVariablesManager.IS_EVEN_WEEK` / `NEXT_EVEN_WEEK_SWAP`.
const IS_EVEN_WEEK: &str = "IS_EVEN_WEEK";
const NEXT_EVEN_WEEK_SWAP: &str = "NEXT_EVEN_WEEK_SWAP";
/// The Frost Lord's Castle zone, listed as closed unless its script opened it.
const FROST_LORD_ZONE: i32 = 18;

fn var_key(prefix: &str, zone_id: i32) -> String {
    format!("{prefix}{zone_id}")
}

fn var_long(world: &World, oid: i32, key: &str, default: i64) -> i64 {
    player_var(world, oid, key)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

/// `isInTimedHuntingZone()`.
pub(crate) fn in_timed_hunting_zone(world: &World, oid: i32) -> bool {
    player_var_int(world, oid, LAST_HUNTING_ZONE_ID, 0) > 0
}

/// `isInTimedHuntingZone(zoneId)`.
fn in_zone(world: &World, oid: i32, zone_id: i32) -> bool {
    player_var_int(world, oid, LAST_HUNTING_ZONE_ID, 0) == zone_id
}

/// `getTimedHuntingZone()`.
pub(crate) fn current_zone(world: &World, oid: i32) -> Option<TimedHuntingZone> {
    let id = player_var_int(world, oid, LAST_HUNTING_ZONE_ID, 0);
    world.data.timed_hunting_zones.get(id).cloned()
}

/// `getTimedHuntingZoneRemainingTime(zoneId)`: milliseconds, never negative.
pub(crate) fn remaining_time(world: &World, oid: i32, zone_id: i32) -> i64 {
    i64::from(player_var_int(world, oid, &var_key(HUNTING_ZONE_TIME, zone_id), 0).max(0))
}

/// `TimedHuntingZoneEnter` / `TimeRestrictFieldUserAlarm`'s time field.
fn remaining_secs(world: &World, oid: i32, zone_id: i32) -> i32 {
    (remaining_time(world, oid, zone_id) / 1000) as i32 + 59
}

/// Sending `TimedHuntingZoneExit` also runs its `runImpl`, which zeroes
/// `LAST_HUNTING_ZONE_ID`.
fn send_exit(world: &mut World, oid: i32, zone_id: i32) {
    set_player_var(world, oid, LAST_HUNTING_ZONE_ID, "0");
    send_to_player(world, oid, sp::ex_time_restrict_field_user_exit(zone_id));
}

/// `teleToLocation(TeleportWhereType.TOWN)` — the exit location of the
/// player's zone first (`MapRegionData.getTeleToLocation`), then the town.
fn to_town(world: &mut World, oid: i32) {
    match current_zone(world, oid).and_then(|z| z.exit_location) {
        Some((x, y, z)) => crate::game_loop::death::teleport_player(world, oid, x, y, z),
        None => crate::game_loop::death::teleport_to_town(world, oid, 0),
    }
}

/// `ExTimedHuntingZoneList` (0xD0:0x181).
pub(crate) fn handle_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let pkt = list_packet(world, oid);
    helpers::send_to_client(world, client_id, pkt);
}

/// `TimedHuntingZoneList`: the zones of this week's swap, the time each has
/// left (a lapsed zone with nothing left shows its fresh allowance).
fn list_packet(world: &World, oid: i32) -> Vec<u8> {
    let now = commons::util::now_millis();
    let even_week = crate::game_loop::upkeep::global_vars::get_bool(world, IS_EVEN_WEEK, true);
    let inside = world
        .objects
        .get_component::<ZoneFlags>(&oid)
        .is_some_and(|f| f.timed_hunting);
    let frost_lord =
        crate::game_loop::upkeep::global_vars::get_bool(world, "AvailableFrostLord", false);
    let has_premium = crate::game_loop::admin::premium::has_premium_status(world, oid);
    let rows: Vec<sp::TimedHuntingZoneRow> = world
        .data
        .timed_hunting_zones
        .all()
        .filter(|z| z.is_even_week == even_week || !z.is_swap_week)
        .map(|z| {
            let mut remaining = remaining_time(world, oid, z.zone_id);
            let entry = var_long(world, oid, &var_key(HUNTING_ZONE_ENTRY, z.zone_id), 0).max(0);
            if remaining == 0 && entry + z.reset_delay < now {
                remaining = z.initial_time;
            }
            sp::TimedHuntingZoneRow {
                zone_id: z.zone_id,
                entry_item_id: z.entry_item_id,
                entry_fee: z.entry_fee,
                weekly: z.weekly,
                min_level: z.min_level,
                max_level: z.max_level,
                initial_time: (z.initial_time / 1000) as i32,
                remaining_time: (remaining / 1000) as i32,
                max_added_time: (z.max_added_time / 1000) as i32,
                remain_refill: player_var_int(
                    world,
                    oid,
                    &var_key(HUNTING_ZONE_REMAIN_REFILL, z.zone_id),
                    z.remain_refill_time,
                ),
                refill_time_max: z.refill_time_max,
                field_activated: !inside && (z.zone_id != FROST_LORD_ZONE || frost_lord),
                premium_only: z.premium_only,
                has_premium,
                use_world_prefix: z.use_world_prefix,
            }
        })
        .collect();
    sp::ex_time_restrict_field_list(&rows)
}

/// The Training Zone's instance template.
const TRAINING_ZONE_TEMPLATE: i32 = 228;
/// The Transcendent templates whose cooldowns the other solo zones share.
const TRANSCENDENT_TEMPLATES: std::ops::RangeInclusive<i32> = 208..=213;

/// `ExTimedHuntingZoneEnter` (0xD0:0x182).
///
/// The commented-out `isInTimedHuntingZone()` guard is Java's: a player
/// already inside can enter again, and pays again. The adena fee needs
/// strictly more adena than the fee.
pub(crate) fn handle_enter(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(zone_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let refusal = if !crate::game_loop::space::zones::has_zone_flag(world, oid, ZoneKind::Peace) {
        Some("Can only enter to a peace zone.")
    } else if crate::game_loop::combat::has_attack_stance(world, oid) {
        Some("You can only enter in time-limited hunting zones while not in combat.")
    } else if world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.reputation < 0)
    {
        Some("You can only enter in time-limited hunting zones when you have positive reputation.")
    } else if world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.is_mounted())
    {
        Some("Cannot use time-limited hunting zones while mounted.")
    } else if crate::game_loop::combat::duel::is_in_duel(world, oid) {
        Some("Cannot use time-limited hunting zones during a duel.")
    } else if world.olympiad.is_in_competition(oid) || world.olympiad.is_registered(oid) {
        Some("Cannot use time-limited hunting zones while waiting for the Olympiad.")
    } else if world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.registered_on_event)
    {
        Some("Cannot use time-limited hunting zones while registered on an event.")
    } else if helpers::instance_of(world, oid) != 0 {
        Some("Cannot use time-limited hunting zones while in an instance.")
    } else {
        None
    };
    if let Some(text) = refusal {
        send_message(world, client_id, text);
        return;
    }
    // `isPrisoner()` waits for the prison (E10).
    let Some(zone) = world.data.timed_hunting_zones.get(zone_id).cloned() else {
        return;
    };
    let level = helpers::level_of(world, oid).unwrap_or(0);
    if level < zone.min_level || level > zone.max_level {
        send_message(
            world,
            client_id,
            "Your level does not correspond the zone equivalent.",
        );
        return;
    }
    if zone.instance_id != 0 && zone.instance_id != TRAINING_ZONE_TEMPLATE {
        return;
    }

    let now = commons::util::now_millis();
    // "TODO: Move shared instance cooldown to XML." — Java's.
    if zone.instance_id > 0 && zone.solo_instance {
        let (ids, text) = if zone.instance_id == TRAINING_ZONE_TEMPLATE {
            (
                TRAINING_ZONE_TEMPLATE..=TRAINING_ZONE_TEMPLATE,
                "The training zone has not reset yet.",
            )
        } else {
            (
                TRANSCENDENT_TEMPLATES,
                "The transcendent instance has not reset yet.",
            )
        };
        for id in ids {
            if crate::game_loop::space::instances::instance_time(world, oid, id) > now {
                send_message(world, client_id, text);
                return;
            }
        }
    }

    let mut end_time = now + remaining_time(world, oid, zone_id);
    let entry_key = var_key(HUNTING_ZONE_ENTRY, zone_id);
    if var_long(world, oid, &entry_key, 0) + zone.reset_delay < now {
        if end_time == now {
            end_time += zone.initial_time;
        }
        set_player_var(world, oid, &entry_key, now.to_string());
    }
    if end_time <= now {
        send_message(
            world,
            client_id,
            "You don't have enough time available to enter the hunting zone.",
        );
        return;
    }
    if zone.entry_item_id == crate::data::item_data::ADENA_ID {
        if crate::game_loop::character::inventory::adena(world, oid) <= zone.entry_fee {
            send_message(world, client_id, "Not enough adena.");
            return;
        }
        crate::game_loop::character::inventory::destroy_item_by_item_id(
            world,
            client_id,
            oid,
            zone.entry_item_id,
            zone.entry_fee,
            true,
        );
    } else if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        zone.entry_item_id,
        zone.entry_fee,
        true,
    ) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS,
        );
        return;
    }
    set_player_var(world, oid, LAST_HUNTING_ZONE_ID, zone_id.to_string());
    set_player_var(
        world,
        oid,
        &var_key(HUNTING_ZONE_TIME, zone_id),
        (end_time - now).to_string(),
    );
    if zone.instance_id == 0 {
        let (x, y, z) = zone.enter_location;
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
    } else {
        // `TimedHunting.onEvent("ENTER")`; its `onEnter` override adds
        // nothing for the Training Zone.
        crate::game_loop::space::instances::enter_instance(world, oid, zone.instance_id);
    }
    let pkt = sp::ex_time_restrict_field_user_enter(
        zone_id,
        (now / 1000) as i32,
        remaining_secs(world, oid, zone_id),
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `ExTimedHuntingZoneLeave` (0xD0:0x183).
pub(crate) fn handle_leave(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if crate::game_loop::combat::has_attack_stance(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_IN_BATTLE);
        return;
    }
    let Some(zone) = current_zone(world, oid) else {
        return;
    };
    match zone.exit_location {
        Some((x, y, z)) => crate::game_loop::death::teleport_player(world, oid, x, y, z),
        None if helpers::instance_of(world, oid) != 0 => {
            crate::game_loop::space::instances::exit(world, oid)
        }
        None => crate::game_loop::death::teleport_to_town(world, oid, 0),
    }
    world.scheduler.schedule(
        world.tick + EXIT_DELAY_TICKS,
        ScheduledTask::TimedHuntingExit {
            player_oid: oid,
            zone_id: zone.zone_id,
        },
    );
}

/// The delayed `TimedHuntingZoneExit` of [`handle_leave`].
pub(crate) fn handle_exit(world: &mut World, oid: i32, zone_id: i32) {
    if world.objects.has_component::<ZoneFlags>(&oid) {
        send_exit(world, oid, zone_id);
    }
}

/// `TimedHuntingZone.onEnter` / `onExit`, edge-triggered off the zone
/// geometry by `revalidate_zone`.
pub(crate) fn on_zone_change(world: &mut World, oid: i32, was: bool, now: bool) {
    if was == now {
        return;
    }
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&oid) {
        f.timed_hunting = now;
    }
    if !now {
        // `onExit`: only the PvP flags, which no zone sets.
        return;
    }
    let zones: Vec<i32> = world
        .data
        .timed_hunting_zones
        .all()
        .map(|z| z.zone_id)
        .collect();
    if let Some(&zone_id) = zones.iter().find(|&&id| in_zone(world, oid, id))
        && remaining_time(world, oid, zone_id) > 0
    {
        start_task(world, oid, zone_id);
        if !world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some_and(|p| p.teleporting)
        {
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
        }
        return;
    }
    if !helpers::is_gm(world, oid) {
        to_town(world, oid);
    }
}

/// `startTimedHuntingZone(zoneId)`: (re)arm the minute countdown.
pub(crate) fn start_task(world: &mut World, oid: i32, zone_id: i32) {
    let seq = world.next_request_seq();
    world
        .objects
        .add_components(&oid, TimedHuntingTask { zone_id, seq });
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::TimedHuntingMinute {
            player_oid: oid,
            seq,
        },
    );
}

/// `stopTimedHuntingZoneTask()`.
pub(crate) fn stop_task(world: &mut World, oid: i32) {
    world.objects.remove_component::<TimedHuntingTask>(&oid);
}

/// One beat of the countdown. The task keeps beating while the player is in
/// some other zone (Java checks the zone, not the task); it ends only when
/// the time runs out or it is stopped.
pub(crate) fn handle_minute(world: &mut World, oid: i32, seq: u64) {
    let Some(task) = world
        .objects
        .get_component::<TimedHuntingTask>(&oid)
        .copied()
        .filter(|t| t.seq == seq)
    else {
        return;
    };
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::TimedHuntingMinute {
            player_oid: oid,
            seq,
        },
    );
    if !in_zone(world, oid, task.zone_id) {
        return;
    }
    let time = remaining_time(world, oid, task.zone_id);
    if time > 0 {
        if time < 300_000 {
            send_sm_to_player(
                world,
                oid,
                sm_ids::THE_TIME_FOR_HUNTING_IN_THIS_ZONE_EXPIRES_IN_S1_MIN_PLEASE_ADD_MORE_TIME,
                &[SmParam::Long(time / 60_000)],
            );
        }
        set_player_var(
            world,
            oid,
            &var_key(HUNTING_ZONE_TIME, task.zone_id),
            (time - 60_000).to_string(),
        );
    } else {
        stop_task(world, oid);
        to_town(world, oid);
        send_sm_bare_to_player(
            world,
            oid,
            sm_ids::THE_HUNTING_ZONE_S_USE_TIME_HAS_EXPIRED_SO_YOU_WERE_MOVED_OUTSIDE,
        );
    }
}

/// `Player.onTeleported`: a player who has left the zone area gets the exit
/// packet and the countdown stops.
pub(crate) fn on_teleported(world: &mut World, oid: i32) {
    let Some(zone) = current_zone(world, oid) else {
        return;
    };
    let inside = world
        .objects
        .get_component::<ZoneFlags>(&oid)
        .is_some_and(|f| f.timed_hunting);
    if !inside {
        send_exit(world, oid, zone.zone_id);
        stop_task(world, oid);
    }
}

/// `Player.doDie`'s timed-zone branch: the corpse clock and its packet.
pub(crate) fn on_death(world: &mut World, oid: i32) {
    if !in_timed_hunting_zone(world, oid) {
        return;
    }
    let seq = world.next_request_seq();
    world.objects.add_components(&oid, TimedHuntingCorpse(seq));
    world.scheduler.schedule(
        world.tick + DECAY_TICKS,
        ScheduledTask::TimedHuntingDecay {
            player_oid: oid,
            seq,
        },
    );
    send_to_player(world, oid, sp::ex_time_restrict_field_die_limit_time());
}

/// `Creature.onDecay` for a player still lying in a timed zone: back to
/// town. A revive in between leaves nothing to decay.
pub(crate) fn handle_decay(world: &mut World, oid: i32, seq: u64) {
    if !world
        .objects
        .get_component::<TimedHuntingCorpse>(&oid)
        .is_some_and(|c| c.0 == seq)
    {
        return;
    }
    world.objects.remove_component::<TimedHuntingCorpse>(&oid);
    if !helpers::is_dead(world, oid) || !in_timed_hunting_zone(world, oid) {
        return;
    }
    stop_task(world, oid);
    to_town(world, oid);
}

/// `CharacterSelect`: a character that logged out inside a zone is placed at
/// its exit or in town before it enters, and taken out of it.
pub(crate) fn relocate_on_select(world: &World, bundle: &mut crate::model::PlayerData) {
    let id = bundle.variables.get_int(LAST_HUNTING_ZONE_ID, 0);
    let Some(zone) = world.data.timed_hunting_zones.get(id) else {
        return;
    };
    let race =
        crate::enums::Race::from_ordinal(bundle.player.race).unwrap_or(crate::enums::Race::Human);
    let p = bundle.position;
    let dest = zone
        .exit_location
        .or_else(|| world.data.map_region.town_respawn(p.x, p.y, p.z, race, 0));
    if let Some((x, y, z)) = dest {
        bundle.position.x = x;
        bundle.position.y = y;
        bundle.position.z = z;
        bundle.region = crate::model::components::space::RegionCell(crate::world::region_of(x, y));
    }
    bundle.variables.remove(LAST_HUNTING_ZONE_ID);
}

/// `DailyResetManager.resetTimedHuntingZones` (`weekly == false`, the
/// non-weekly zones) and `resetTimedHuntingZonesWeekly` (`weekly == true`).
pub(crate) fn reset(world: &mut World, weekly: bool) {
    let zones: Vec<i32> = world
        .data
        .timed_hunting_zones
        .all()
        .filter(|z| z.weekly == weekly)
        .map(|z| z.zone_id)
        .collect();
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for zone_id in zones {
        for prefix in [
            HUNTING_ZONE_ENTRY,
            HUNTING_ZONE_TIME,
            HUNTING_ZONE_REMAIN_REFILL,
        ] {
            let var = var_key(prefix, zone_id);
            let _ = world
                .db
                .send(crate::db::DbCommand::DeleteCharVarForAll { var: var.clone() });
            for &oid in &online {
                unset_player_var(world, oid, &var);
            }
        }
    }
    tracing::info!("Special Hunting Zones have been reset.");
}

/// `DailyResetManager.checkWeekSwap`: past the stamped swap time, flip the
/// even week and stamp the next Wednesday 06:25.
pub(crate) fn check_week_swap(world: &mut World) {
    use crate::game_loop::upkeep::global_vars;
    let now = commons::util::now_millis();
    if global_vars::get_i64(world, NEXT_EVEN_WEEK_SWAP, 0) >= now {
        return;
    }
    let even = global_vars::get_bool(world, IS_EVEN_WEEK, true);
    global_vars::set(world, IS_EVEN_WEEK, !even);
    global_vars::set(world, NEXT_EVEN_WEEK_SWAP, next_wednesday_0625(now));
}

/// `TimeUtil.getNextDayTime(WEDNESDAY, 6, 25)`: the next Wednesday 06:25
/// strictly after `now` (UTC).
fn next_wednesday_0625(now: i64) -> i64 {
    use crate::game_loop::time::MILLIS_PER_DAY;
    let day = now.div_euclid(MILLIS_PER_DAY);
    let at = 6 * 3_600_000 + 25 * 60_000;
    // `(day + 4) % 7`: 0 = Sunday, 3 = Wednesday.
    let mut d = day + (3 - (day + 4).rem_euclid(7)).rem_euclid(7);
    if d * MILLIS_PER_DAY + at <= now {
        d += 7;
    }
    d * MILLIS_PER_DAY + at
}

/// `AddHuntingTime` / `CanUseHuntingTimeIncreaseItemSkillCondition`'s shared
/// test: the added time keeps under the zone's cap, and the refill pool
/// covers it. The pool is in seconds and `time` in milliseconds, so
/// `time < pool` almost never holds — Java's comparison as written.
pub(crate) fn can_add_time(world: &World, oid: i32, zone_id: i32, time: i64) -> bool {
    let Some(zone) = world.data.timed_hunting_zones.get(zone_id) else {
        return false;
    };
    let remaining = remaining_time(world, oid, zone_id);
    if remaining > 0 && remaining + time > zone.max_added_time {
        return false;
    }
    let pool = i64::from(player_var_int(
        world,
        oid,
        &var_key(HUNTING_ZONE_REMAIN_REFILL, zone_id),
        zone.remain_refill_time,
    ));
    !(time < pool || pool == 0)
}

/// `AddHuntingTime.instant`: charge the zone's clock from the refill pool.
/// `false` when refused — the caller refunds the item.
pub(crate) fn add_time(world: &mut World, oid: i32, zone_id: i32, time: i64) -> bool {
    if !can_add_time(world, oid, zone_id, time) {
        return false;
    }
    let Some(zone) = world.data.timed_hunting_zones.get(zone_id).cloned() else {
        return false;
    };
    let pool = i64::from(player_var_int(
        world,
        oid,
        &var_key(HUNTING_ZONE_REMAIN_REFILL, zone_id),
        zone.remain_refill_time,
    ));
    // `getLong(HUNTING_ZONE_TIME, initialTime)`: an untouched zone charges on
    // top of its fresh allowance.
    let remain = var_long(
        world,
        oid,
        &var_key(HUNTING_ZONE_TIME, zone_id),
        zone.initial_time,
    );
    let new_pool = pool - time / 1000;
    set_player_var(
        world,
        oid,
        &var_key(HUNTING_ZONE_TIME, zone_id),
        (remain + time).to_string(),
    );
    set_player_var(
        world,
        oid,
        &var_key(HUNTING_ZONE_REMAIN_REFILL, zone_id),
        new_pool.to_string(),
    );
    send_to_player(
        world,
        oid,
        sp::ex_time_restrict_field_user_charge_result(
            zone_id,
            ((remain + time) / 1000) as i32,
            new_pool as i32,
            (time / 1000) as i32,
        ),
    );
    if in_zone(world, oid, zone_id) {
        start_task(world, oid, zone_id);
        let pkt =
            sp::ex_time_restrict_field_user_alarm(zone_id, remaining_secs(world, oid, zone_id));
        send_to_player(world, oid, pkt);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_swap_is_the_coming_wednesday_0625() {
        let day = commons::util::days_from_civil(2026, 11, 3); // a Tuesday
        let tue = day * 86_400_000;
        let wed = (day + 1) * 86_400_000 + 23_100_000;
        assert_eq!(next_wednesday_0625(tue), wed);
        assert_eq!(next_wednesday_0625(wed - 1), wed);
        assert_eq!(next_wednesday_0625(wed), wed + 7 * 86_400_000);
    }
}
