//! The Orc Fortress battle: Java `FortSiege`, `Fort` and `FortManager` for
//! fortress 122, the one `fort` row Essence ships. With `OrcFortressEnable`
//! the battle is set for `OrcFortressTime` the next time the clock reaches
//! it. The last 20 minutes count down on the HUD; the battle opens the gate,
//! fills the fortress with orcs, brings the flag sentries Greg 20 minutes in
//! and ends after 30, sending everyone not of the owning clan out of the
//! battlefield to town.
//!
//! The flag the sentries drop is [`super::combat_flag`]; raising it on the
//! flagpole and the change of owner are [`super::fort_capture`]; the
//! owner's timers are [`super::fort_updater`]; the fortress's NPC scripts
//! are `scripts::orc_fortress`.
//!
//! Java quirks kept:
//! - The battle is set once, when the fortress loads: nothing schedules
//!   the next day's, so the fortress fights once per server start.
//! - The preparation NPCs spawn at the load, whatever the time left.
//! - The countdown messages and the start's go to the participating clans
//!   only: the attackers' and the owner's. Only `//add_fortattacker`
//!   registers an attacker; the rows load into the list at the start alone
//!   (`loadSiegeClan`), and the end clears both.
//! - `_siegeStartTask` holds only the first step of a countdown, so a
//!   cancel (the start, `clearSiegeClan`) stops nothing already chained; a
//!   held step not yet run is dropped.
//! - `startAutoTask` on this fortress runs a 3600 step, which only spawns
//!   the preparation NPCs and logs an unknown siege time.
//! - The HUD's clock is the epoch millis cast to `int`, then divided: a
//!   wrapped value.
//! - The Greg message goes out over the fortress area even when the battle
//!   has already ended.
//! - The end stores a siege date three hours on (`fort.siegeDate`), which
//!   nothing reads for this fortress.
//!
//! Not kept:
//! - The battle is set for `OrcFortressTime` in UTC, as the port's other
//!   calendars; Java uses the server's zone.
//! - The fortress's battlefield is a combat zone (`ZoneId.PVP`, combat zone
//!   messages, the exit flag) during the battle, but sets no `ZoneId.SIEGE`
//!   or `NO_SUMMON_FRIEND`.
//! - The fame task: `FortressZoneFameAquirePoints` is 0 on this dist.

use crate::db::DbCommand;
use crate::model::fort::Fort;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `FortManager.ORC_FORTRESS`.
pub(crate) const ORC_FORTRESS: i32 = 122;
/// The gate `openOrcFortressDoors` opens.
const GATE: i32 = 23170012;
/// The spawn template whose groups are the preparation NPCs.
const PREPARATION_TEMPLATE: &str = "orc_fortress_preparation_npcs";
const OWNER_NPCS: &str = "orc_fortress_owner_npcs";
const MONSTERS: &str = "orc_fortress";
const RUNNERS: &str = "orc_runners";
const INSIDE: &str = "orc_fortress_inside";
const JERAS_GUARDS: &str = "orc_fortress_jeras_guards";
/// `FortSiege.ORC_FORTRESS_GREG_*_SPAWN`.
const GREG_GROUPS: [&str; 3] = [
    "orc_fortress_greg_upper_left",
    "orc_fortress_greg_upper_right",
    "orc_fortress_greg_bottom_right",
];
/// `FORTRESS_ZONE`, where the Greg message goes.
const GENERAL_AREA: &str = "orc_fortress_general_area";
/// `NpcStringId.FLAG_SENTRY_GREG_HAS_APPEARED`.
const FLAG_SENTRY_GREG_HAS_APPEARED: i32 = 1_804_011;
const SIEGE_LENGTH_MS: i64 = 30 * 60_000;
const GREG_DELAY_MS: i64 = 20 * 60_000;
/// `FortSiege.ini` `SuspiciousMerchantRespawnDelay`, minutes.
const SUSPICIOUS_MERCHANT_RESPAWN_DELAY: i64 = 180;
/// `FortSiege.ini` `AttackerMaxClans`.
const ATTACKER_MAX_CLANS: usize = 500;

/// `FortManager.loadInstances`: the fortress's row, then its siege's
/// `checkAutoTask`.
pub(crate) fn on_loaded(world: &mut World, forts: Vec<Fort>) {
    world.orc_fortress = forts.into_iter().find(|f| f.id == ORC_FORTRESS);
    let now = commons::util::now_millis();
    super::fort_updater::schedule_at_load(world, now);
    check_auto_task(world, now);
}

/// `FortSiege.checkAutoTask`.
pub(crate) fn check_auto_task(world: &mut World, now: i64) {
    let Some(fort) = world.orc_fortress.as_ref() else {
        return;
    };
    if fort.start_task != 0 {
        return;
    }
    if !world.cfg.orc_fortress.enabled {
        // The generic fortress's branch: a date gone by clears the date and
        // the registrations; otherwise the registered clans load, and with
        // any the countdown is set at the step the time left reaches.
        let delay = fort.siege_date - now;
        if delay < 0 {
            save_siege_date(world, 0);
            clear_siege_clan(world, now);
            return;
        }
        load_siege_clan(world);
        if world
            .orc_fortress
            .as_ref()
            .is_none_or(|f| f.attackers.is_empty())
        {
            return;
        }
        // Over an hour holds a 3600 step, which the 600 step then replaces
        // in `_siegeStartTask` — the 3600 one still runs.
        if delay > 3_600_000 {
            schedule_countdown(world, 3600, delay - 3_600_000, 0);
        }
        let (time, at) = match delay {
            d if d > 600_000 => (600, d - 600_000),
            d if d > 300_000 => (300, d - 300_000),
            d if d > 60_000 => (60, d - 60_000),
            _ => (60, 0),
        };
        let handle = new_start_task(world);
        schedule_countdown(world, time, at, handle);
        return;
    }
    let cfg = &world.cfg.orc_fortress;
    let day = now.div_euclid(crate::game_loop::time::MILLIS_PER_DAY);
    let mut date = day * crate::game_loop::time::MILLIS_PER_DAY
        + i64::from(cfg.hour) * crate::game_loop::time::MILLIS_PER_HOUR
        + i64::from(cfg.minute) * crate::game_loop::time::MILLIS_PER_MINUTE;
    if date < now {
        date += crate::game_loop::time::MILLIS_PER_DAY;
    }
    save_siege_date(world, date);
    // The held task runs at once and schedules the rest, so a cancel finds
    // it already done.
    new_start_task(world);
    run_start_task(world, 0, date - now, now);
}

/// A fresh `_siegeStartTask` handle, now held.
fn new_start_task(world: &mut World) -> u64 {
    let Some(f) = world.orc_fortress.as_mut() else {
        return 0;
    };
    f.start_task_handles += 1;
    f.start_task = f.start_task_handles;
    f.start_task
}

/// `_siegeStartTask.cancel(true); _siegeStartTask = null`.
fn cancel_start_task(world: &mut World) {
    if let Some(f) = world.orc_fortress.as_mut() {
        f.start_task = 0;
    }
}

/// `FortSiege.loadSiegeClan`: the attackers become the table's rows.
fn load_siege_clan(world: &mut World) {
    if let Some(f) = world.orc_fortress.as_mut() {
        f.attackers = f.registered.clone();
    }
}

/// `FortSiege.startAutoTask(setTime)`.
pub(crate) fn start_auto_task(world: &mut World, set_time: bool, now: i64) {
    if world
        .orc_fortress
        .as_ref()
        .is_none_or(|f| f.start_task != 0)
    {
        return;
    }
    if set_time {
        // `setSiegeDateTime(false)`: an hour from now.
        save_siege_date(world, now + 60 * crate::game_loop::time::MILLIS_PER_MINUTE);
    }
    let owner = owner_clan_id(world);
    if owner != 0 {
        let pkt = sp::system_message_with(sm_ids::A_FORTRESS_IS_UNDER_ATTACK, &[]);
        for oid in crate::game_loop::clans::online_members(world, owner) {
            crate::game_loop::helpers::send_to_player(world, oid, pkt.clone());
        }
    }
    // `ScheduleStartSiegeTask(3600)` at no delay: for this fortress a 3600
    // step only spawns the preparation NPCs and logs an unknown time.
    new_start_task(world);
    run_start_task(world, 3600, 0, now);
}

/// `FortSiege.addAttacker(player, checkConditions = false)`: 0 for a
/// clanless player, else 4 — even when the row was not written.
pub(crate) fn add_attacker(world: &mut World, clan_id: i32, now: i64) -> i32 {
    if clan_id == 0 {
        return 0;
    }
    let Some(fort) = world.orc_fortress.as_mut() else {
        return 0;
    };
    // `saveSiegeClan`: under `AttackerMaxClans`, and only a new row — the
    // table's key refuses a second, and the refusal skips the list.
    if fort.attackers.len() < ATTACKER_MAX_CLANS && !fort.registered.contains(&clan_id) {
        fort.registered.push(clan_id);
        fort.attackers.push(clan_id);
        let _ = world.db.send(DbCommand::InsertFortSiegeClan {
            fort_id: ORC_FORTRESS,
            clan_id,
        });
    }
    if world
        .orc_fortress
        .as_ref()
        .is_some_and(|f| f.attackers.len() == 1)
    {
        start_auto_task(world, true, now);
    }
    4
}

/// `FortSiege.clearSiegeClan`.
pub(crate) fn clear_siege_clan(world: &mut World, now: i64) {
    let owner = owner_clan_id(world);
    let _ = world.db.send(DbCommand::ClearFortSiegeClans {
        fort_id: ORC_FORTRESS,
        owner,
    });
    if let Some(f) = world.orc_fortress.as_mut() {
        f.registered.clear();
        f.attackers.clear();
    }
    if in_progress(world) {
        end_siege(world, now);
    }
    cancel_start_task(world);
}

/// `FortManager.getFort(player)` with its siege running and `getFlag(clan)`:
/// the attacking clan's headquarters, when `oid` stands on the battlefield.
pub(crate) fn flag_here(world: &World, oid: i32, clan_id: i32) -> Option<i32> {
    if !in_active_zone_of(world, oid) {
        return None;
    }
    let fort = world.orc_fortress.as_ref()?;
    if !fort.attackers.contains(&clan_id) {
        return None;
    }
    fort.flags
        .iter()
        .find(|&&(c, _)| c == clan_id)
        .map(|&(_, oid)| oid)
}

/// `FortSiegeManager.checkIsRegistered(clan, fortId)`: a `fortsiege_clans`
/// row.
pub(crate) fn is_registered(world: &World, clan_id: i32) -> bool {
    clan_id != 0
        && world
            .orc_fortress
            .as_ref()
            .is_some_and(|f| f.registered.contains(&clan_id))
}

/// `saveSiegeDate`, with the date it saves.
fn save_siege_date(world: &mut World, date: i64) {
    if let Some(f) = world.orc_fortress.as_mut() {
        f.siege_date = date;
    }
    let _ = world.db.send(DbCommand::UpdateFortSiegeDate {
        fort_id: ORC_FORTRESS,
        siege_date: date,
    });
}

/// The HUD's clock: `(int) Calendar.getTimeInMillis() / 1000`.
fn hud_clock(now: i64) -> i32 {
    (now as i32) / 1000
}

fn schedule_countdown(world: &mut World, time: i32, delay_ms: i64, handle: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms.max(0)),
        ScheduledTask::OrcFortressCountdown { time, handle },
    );
}

/// A countdown step firing; a held step cancelled since is dropped.
pub(crate) fn handle_countdown(world: &mut World, time: i32, handle: u64) {
    if handle != 0
        && world
            .orc_fortress
            .as_ref()
            .is_none_or(|f| f.start_task != handle)
    {
        return;
    }
    run_start_task(world, time, 0, commons::util::now_millis());
}

/// `ScheduleStartSiegeTask.run`: `initial_delay` is set only by the load,
/// which picks the first step.
fn run_start_task(world: &mut World, time: i32, initial_delay: i64, now: i64) {
    let Some(fort) = world.orc_fortress.as_ref() else {
        return;
    };
    if fort.in_progress {
        return;
    }
    if !fort.preparation_spawned {
        if let Some(f) = world.orc_fortress.as_mut() {
            f.preparation_spawned = true;
        }
        spawn_preparation_npcs(world);
    }
    if initial_delay != 0 {
        let next = if initial_delay >= 1_200_000 {
            1200
        } else {
            set_in_preparation(world, true);
            let next = match initial_delay {
                d if d >= 600_000 => 600,
                d if d >= 300_000 => 300,
                d if d >= 60_000 => 60,
                d if d >= 30_000 => 30,
                d if d >= 10_000 => 10,
                d if d >= 5_000 => 5,
                _ => 0,
            };
            world.broadcast_to_all_online(&sp::ex_aden_fortress_siege_hud_info(
                ORC_FORTRESS,
                0,
                hud_clock(now),
                (initial_delay as i32) / 1000,
            ));
            next
        };
        schedule_countdown(world, next, initial_delay - i64::from(next) * 1000, 0);
        return;
    }
    let starts_in = |id, n| sp::system_message_with(id, &[SmParam::Int(n)]);
    match time {
        1200 => {
            set_in_preparation(world, true);
            announce_to_player(
                world,
                &starts_in(sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_MIN, 20),
            );
            world.broadcast_to_all_online(&sp::ex_aden_fortress_siege_hud_info(
                ORC_FORTRESS,
                0,
                hud_clock(now),
                1200,
            ));
            schedule_countdown(world, 600, 600_000, 0);
        }
        600 => {
            announce_to_player(
                world,
                &starts_in(sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_MIN, 10),
            );
            schedule_countdown(world, 300, 300_000, 0);
        }
        300 => {
            announce_to_player(
                world,
                &starts_in(sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_MIN, 5),
            );
            schedule_countdown(world, 60, 240_000, 0);
        }
        60 => {
            announce_to_player(
                world,
                &starts_in(sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_MIN, 1),
            );
            schedule_countdown(world, 30, 30_000, 0);
        }
        30 => {
            announce_to_player(
                world,
                &starts_in(sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_SEC, 30),
            );
            schedule_countdown(world, 10, 20_000, 0);
        }
        10 => {
            announce_to_player(
                world,
                &starts_in(sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_SEC, 10),
            );
            schedule_countdown(world, 5, 5_000, 0);
        }
        5 => schedule_countdown(world, 1, 4_000, 0),
        1 => schedule_countdown(world, 0, 1_000, 0),
        0 => {
            set_in_preparation(world, false);
            start_siege(world, now);
        }
        _ => tracing::warn!("OrcFortress: unknown siege time: {time}"),
    }
}

fn set_in_preparation(world: &mut World, value: bool) {
    if let Some(f) = world.orc_fortress.as_mut() {
        f.in_preparation = value;
    }
}

/// `announceToPlayer`: the attacking clans' online members, then the
/// owner's. Only `//add_fortattacker` registers a clan for this fortress.
pub(crate) fn announce_to_player(world: &World, pkt: &[u8]) {
    for clan_id in participants(world) {
        for oid in crate::game_loop::clans::online_members(world, clan_id) {
            crate::game_loop::helpers::send_to_player(world, oid, pkt.to_vec());
        }
    }
}

/// The attackers, in their order, then the owner (if any) — the clans
/// `announceToPlayer` and `updatePlayerSiegeStateFlags` walk.
fn participants(world: &World) -> Vec<i32> {
    let Some(fort) = world.orc_fortress.as_ref() else {
        return Vec::new();
    };
    let mut clans = fort.attackers.clone();
    if fort.owner_clan_id != 0 {
        clans.push(fort.owner_clan_id);
    }
    clans
}

/// `Fort.getOwnerClan().getId()`, 0 for none.
pub(crate) fn owner_clan_id(world: &World) -> i32 {
    world.orc_fortress.as_ref().map_or(0, |f| f.owner_clan_id)
}

/// `Clan.getFortId`: the fortress the clan owns, 0 for none.
pub(crate) fn fort_id_of_clan(world: &World, clan_id: i32) -> i32 {
    if clan_id != 0 && owner_clan_id(world) == clan_id {
        ORC_FORTRESS
    } else {
        0
    }
}

/// `FortSiege.isInProgress`.
pub(crate) fn in_progress(world: &World) -> bool {
    world.orc_fortress.as_ref().is_some_and(|f| f.in_progress)
}

/// Inside the fortress's battlefield while the battle runs (the active
/// `SiegeZone`).
pub(crate) fn in_active_zone(world: &World, x: i32, y: i32, z: i32) -> bool {
    in_progress(world)
        && world
            .data
            .zone_data
            .in_fort_siege_zone(ORC_FORTRESS, x, y, z)
}

/// [`in_active_zone`] at a creature's position.
pub(crate) fn in_active_zone_of(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::space::Position>(&oid)
        .is_some_and(|p| in_active_zone(world, p.x, p.y, p.z))
}

/// `updatePlayerSiegeStateFlags`: the attackers' online members take siege
/// state 1, the owner's (the defenders) 2; a clear resets both.
pub(crate) fn update_player_siege_state_flags(world: &mut World, clear: bool) {
    let owner = owner_clan_id(world);
    for clan_id in participants(world) {
        // A clan both attacking and owning is walked twice, as in Java; the
        // owner's pass is the last.
        let state = if clan_id == owner { 2 } else { 1 };
        let members = crate::game_loop::clans::online_members(world, clan_id);
        for &oid in &members {
            if let Some(p) = world
                .objects
                .get_component_mut::<crate::model::Player>(&oid)
            {
                p.siege_state = if clear { 0 } else { state };
                p.siege_side = if clear { 0 } else { ORC_FORTRESS };
            }
        }
        for oid in members {
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
            crate::game_loop::combat::pvp::broadcast_siege_relation(world, oid);
        }
    }
}

/// `FortSiege.startSiege`.
pub(crate) fn start_siege(world: &mut World, now: i64) {
    let Some(fort) = world.orc_fortress.as_mut() else {
        return;
    };
    if fort.in_progress {
        return;
    }
    // A held start task is cancelled (`despawnSuspiciousMerchant` has no
    // merchant here) and dropped.
    fort.start_task = 0;
    fort.in_progress = true;
    // `loadSiegeClan`.
    fort.attackers = fort.registered.clone();
    fort.flag_count = 0;
    fort.seq += 1;
    fort.siege_end = now + SIEGE_LENGTH_MS;
    let seq = fort.seq;
    update_player_siege_state_flags(world, false);
    crate::game_loop::npc::doors::open_door_by_id(world, GATE);
    despawn_named(world, OWNER_NPCS);
    crate::game_loop::space::zones::refresh_siege_zone_for_all(world);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(GREG_DELAY_MS),
        ScheduledTask::OrcFortressGregSpawn { seq },
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SIEGE_LENGTH_MS),
        ScheduledTask::OrcFortressSiegeEnd { seq },
    );
    announce_to_player(
        world,
        &sp::system_message_with(sm_ids::THE_FORTRESS_BATTLE_HAS_BEGUN, &[]),
    );
    save_siege_date(world, 0);
    spawn_named(world, MONSTERS, Some((5, 0)));
    // `setRespawnDelay(5, 10)`: 1 to 15 seconds.
    spawn_named(world, RUNNERS, Some((8, 7)));
    spawn_named(world, INSIDE, Some((5, 0)));
    spawn_named(world, JERAS_GUARDS, Some((160, 0)));
    tracing::info!("FortSiege: Siege of Orc Fortress fort started.");
    // `announceStartToPlayers`.
    world.broadcast_to_all_online(&sp::ex_aden_fortress_siege_hud_info(
        ORC_FORTRESS,
        1,
        0,
        30 * 60,
    ));
    world.broadcast_to_all_online(&sp::system_message_with(
        sm_ids::SEAL_THE_SEAL_TOWER_AND_CONQUER_ORC_FORTRESS,
        &[],
    ));
}

/// `ScheduleGregSentrySpawnTask`.
pub(crate) fn handle_greg_spawn(world: &mut World, seq: u64) {
    if world.orc_fortress.as_ref().is_none_or(|f| f.seq != seq) {
        return;
    }
    let pkt = sp::ex_show_screen_message_npc_string_effect(
        FLAG_SENTRY_GREG_HAS_APPEARED,
        2,
        8000,
        true,
        &[],
    );
    if let Some(zone) = world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == GENERAL_AREA)
    {
        for oid in world.in_game_player_oids() {
            if crate::game_loop::helpers::in_zone(world, oid, zone) {
                crate::game_loop::helpers::send_to_player(world, oid, pkt.clone());
            }
        }
    }
    if !in_progress(world) {
        return;
    }
    for group in GREG_GROUPS {
        spawn_named(world, group, Some((0, 0)));
    }
}

/// `ScheduleEndSiegeTask`.
pub(crate) fn handle_siege_end(world: &mut World, seq: u64) {
    if world.orc_fortress.as_ref().is_none_or(|f| f.seq != seq) {
        return;
    }
    end_siege(world, commons::util::now_millis());
}

/// `FortSiege.endSiege`.
pub(crate) fn end_siege(world: &mut World, now: i64) {
    let Some(fort) = world.orc_fortress.as_mut() else {
        return;
    };
    if !fort.in_progress {
        return;
    }
    fort.seq += 1;
    if !super::combat_flag::on_siege_end(world) {
        return;
    }
    for group in [MONSTERS, RUNNERS, INSIDE, JERAS_GUARDS]
        .into_iter()
        .chain(GREG_GROUPS)
    {
        despawn_named(world, group);
    }
    despawn_preparation_npcs(world);
    if let Some(f) = world.orc_fortress.as_mut() {
        f.in_progress = false;
        f.preparation_spawned = false;
    }
    remove_flags(world);
    teleport_attackers_to_town(world);
    update_player_siege_state_flags(world, true);
    banish_foreigners(world);
    crate::game_loop::space::zones::refresh_siege_zone_for_all(world);
    save_siege_date(world, 0);
    clear_siege_clan(world, now);
    crate::game_loop::npc::doors::close_door_by_id(world, GATE);
    spawn_named(world, OWNER_NPCS, None);
    // `setSiegeDateTime(true)`.
    save_siege_date(
        world,
        now + SUSPICIOUS_MERCHANT_RESPAWN_DELAY * crate::game_loop::time::MILLIS_PER_MINUTE,
    );
    tracing::info!("FortSiege: Siege of Orc Fortress fort finished.");
    // `announceEndToPlayers`.
    world.broadcast_to_all_online(&sp::ex_aden_fortress_siege_hud_info(ORC_FORTRESS, 0, 0, 0));
}

/// `removeFlags` / `unSpawnFlags`: every listed attacker's headquarters is
/// deleted. A flag whose clan is no longer listed stays.
fn remove_flags(world: &mut World) {
    let Some(f) = world.orc_fortress.as_mut() else {
        return;
    };
    let attackers = f.attackers.clone();
    let (gone, kept): (Vec<_>, Vec<_>) = f
        .flags
        .iter()
        .copied()
        .partition(|(c, _)| attackers.contains(c));
    f.flags = kept;
    for (_, oid) in gone {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
}

/// `teleportPlayer(Attacker, TOWN)`: the attackers' online members in the
/// siege (`isInSiege`: on the battlefield), GMs and the jailed aside.
fn teleport_attackers_to_town(world: &mut World) {
    let attackers = world
        .orc_fortress
        .as_ref()
        .map(|f| f.attackers.clone())
        .unwrap_or_default();
    let mut players = Vec::new();
    for clan_id in attackers {
        for oid in crate::game_loop::clans::online_members(world, clan_id) {
            let on_field = world
                .objects
                .get_component::<crate::model::components::space::Position>(&oid)
                .is_some_and(|p| {
                    world
                        .data
                        .zone_data
                        .in_fort_siege_zone(ORC_FORTRESS, p.x, p.y, p.z)
                });
            let exempt = world
                .objects
                .get_component::<crate::model::Player>(&oid)
                .is_some_and(|p| p.is_gm(&world.data) || p.jailed);
            if on_field && !exempt {
                players.push(oid);
            }
        }
    }
    for oid in players {
        crate::game_loop::death::teleport_to_town(world, oid);
    }
}

/// `SiegeZone.banishForeigners(ownerId)`: everyone on the battlefield not of
/// the owning clan (-1 with none, so a clanless player too) goes to town.
fn banish_foreigners(world: &mut World) {
    let owner = match owner_clan_id(world) {
        0 => -1,
        id => id,
    };
    let inside: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            world
                .objects
                .get_component::<crate::model::components::space::Position>(&oid)
                .is_some_and(|p| {
                    world
                        .data
                        .zone_data
                        .in_fort_siege_zone(ORC_FORTRESS, p.x, p.y, p.z)
                })
                && crate::game_loop::clans::clan_of_or_zero(world, oid) != owner
        })
        .collect();
    for oid in inside {
        crate::game_loop::death::teleport_to_town(world, oid);
    }
}

/// `EnterWorld`: a member of the owning clan joins the battle's defenders
/// (here past the first `UserInfo`, so it is sent again), and the HUD shows
/// the countdown or the battle (`showHUDToPlayer`).
pub(crate) fn on_enter_world(world: &mut World, oid: i32, now: i64) {
    let Some(fort) = world.orc_fortress.clone() else {
        return;
    };
    let clan_id = crate::game_loop::clans::clan_of_or_zero(world, oid);
    // `checkIsAttacker` first, then `checkIsDefender`.
    let state = if fort.attackers.contains(&clan_id) && clan_id != 0 {
        1
    } else if fort.owner_clan_id != 0 && clan_id == fort.owner_clan_id {
        2
    } else {
        0
    };
    if fort.in_progress
        && state != 0
        && let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&oid)
    {
        p.siege_state = state;
        p.siege_side = ORC_FORTRESS;
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
    let pkt = if fort.in_preparation {
        sp::ex_aden_fortress_siege_hud_info(
            ORC_FORTRESS,
            0,
            hud_clock(now),
            ((fort.siege_date - now) as i32) / 1000,
        )
    } else if fort.in_progress {
        sp::ex_aden_fortress_siege_hud_info(
            ORC_FORTRESS,
            1,
            hud_clock(now),
            ((fort.siege_end - now) / 1000) as i32,
        )
    } else {
        return;
    };
    crate::game_loop::helpers::send_to_player(world, oid, pkt);
}

/// Every group named `name`, any template: `SpawnGroup.spawnAll`, with the
/// respawn `setRespawnDelay`/`stopRespawn` lays over it, or the group's own
/// with `None`.
pub(crate) fn spawn_named(world: &mut World, name: &str, respawn: Option<(i32, i32)>) {
    for (spawn_idx, group_idx) in groups_named(world, |_, group| group == Some(name)) {
        match respawn {
            Some(r) => world
                .spawn_respawn_overrides
                .insert((spawn_idx, group_idx), r),
            None => world
                .spawn_respawn_overrides
                .remove(&(spawn_idx, group_idx)),
        };
        for oid in crate::game_loop::npc::spawn_scripts::spawn_group(world, spawn_idx, group_idx) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
}

/// `SpawnGroup.despawnAll`, which stops the respawns too.
fn despawn_named(world: &mut World, name: &str) {
    for key in groups_named(world, |_, group| group == Some(name)) {
        despawn_group(world, key);
    }
}

fn spawn_preparation_npcs(world: &mut World) {
    for (spawn_idx, group_idx) in groups_named(world, |template, _| {
        template.is_some_and(|t| t.contains(PREPARATION_TEMPLATE))
    }) {
        world
            .spawn_respawn_overrides
            .remove(&(spawn_idx, group_idx));
        for oid in crate::game_loop::npc::spawn_scripts::spawn_group(world, spawn_idx, group_idx) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
}

fn despawn_preparation_npcs(world: &mut World) {
    for key in groups_named(world, |template, _| {
        template.is_some_and(|t| t.contains(PREPARATION_TEMPLATE))
    }) {
        despawn_group(world, key);
    }
}

fn despawn_group(world: &mut World, (spawn_idx, group_idx): (usize, usize)) {
    world
        .spawn_respawn_overrides
        .insert((spawn_idx, group_idx), (0, 0));
    crate::game_loop::npc::spawn_scripts::despawn_group(world, spawn_idx, group_idx);
}

/// `(spawn_idx, group_idx)` of every group the filter takes, given the
/// template's and the group's names.
fn groups_named(
    world: &World,
    filter: impl Fn(Option<&str>, Option<&str>) -> bool,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (spawn_idx, template) in world.data.spawn_data.spawns.iter().enumerate() {
        for (group_idx, group) in template.groups.iter().enumerate() {
            if filter(template.name.as_deref(), group.name.as_deref()) {
                out.push((spawn_idx, group_idx));
            }
        }
    }
    out
}

/// `Fort.resetDoors`: every door on the fortress's battlefield is closed if
/// open and then opened if closed — so it ends open — revived, and brought
/// back to full HP. No door upgrade is ever stored here.
pub(crate) fn reset_doors(world: &mut World) {
    use crate::model::door::Door;
    let mut doors: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<&Door>(|d| doors.push(d.object_id));
    doors.retain(|oid| {
        world
            .objects
            .get_component::<crate::model::components::space::Position>(oid)
            .is_some_and(|p| {
                world
                    .data
                    .zone_data
                    .in_fort_siege_zone(ORC_FORTRESS, p.x, p.y, p.z)
            })
    });
    doors.sort_unstable();
    for oid in doors {
        let Some(door_id) = world.objects.get_component::<Door>(&oid).map(|d| d.door_id) else {
            continue;
        };
        if world.geo.doors.is_open(door_id) {
            crate::game_loop::npc::doors::close_door(world, oid);
        }
        if !world.geo.doors.is_open(door_id) {
            crate::game_loop::npc::doors::open_door(world, oid);
        }
        let max_hp = world.data.door_data.get(door_id).map_or(1, |t| t.hp_max);
        let restored = world
            .objects
            .get_component_mut::<Door>(&oid)
            .is_some_and(|d| {
                let low = d.current_hp < max_hp;
                d.current_hp = max_hp;
                low
            });
        if restored {
            crate::game_loop::npc::doors::broadcast_status(world, oid);
        }
    }
}
