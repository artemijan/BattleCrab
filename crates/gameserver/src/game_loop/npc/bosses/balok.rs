//! The Balok battle: the `ai/bosses/Balok` script and its
//! `BattleWithBalokManager`.
//!
//! Every day at `BalokTime` the battle is announced; 20 minutes later the
//! `BalokBattleground` mobs spawn and the 30-minute battle runs. Kills score
//! points (ten for a scorpion). The server's points bring on two waves of
//! intermediate bosses, then Balok, or Lord Balok. The battle ends when the
//! final boss dies or the 30 minutes run out. Players with 1,000 points or
//! more may then claim the reward from the battle window, and 40 minutes
//! after the end the top 30 get a mail.
//!
//! Java quirks kept:
//! - Nothing is reset between days: the stage, the points, the boss states
//!   and the players' points carry over, so a second day starts where the
//!   first ended.
//! - At the end, the first online player under 1,000 points stops the
//!   reward loop: later players get no reward, the 30-minute end is not
//!   cancelled and the ranking mail is never scheduled.
//! - Looking at a player's points (the battle window, the end's loop)
//!   enters them in the ranking with 0.
//! - Killing the final boss ends the battle, and the 30-minute end still
//!   runs it again unless that cancel was reached.
//! - Lord Balok is not tracked, so the end does not remove him.
//! - The ranking packet's rows go out as points, name, rank (Java's holder
//!   takes its arguments swapped).
//! - The manager's stage and points, which the boss window reads, are
//!   updated only where Java updates them.
//!
//! Not kept:
//! - Players tied on points rank in the order they first scored; Java's is
//!   `ConcurrentHashMap` order.
//! - The start time is `BalokTime` in UTC, as the port's other calendars.
//! - The end's reward loop walks the online players in the port's order.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::upkeep::global_vars;
use crate::model::components::player::PlayerVariables;
use crate::network::server_packets::{self as sp, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

const SCORPION: i32 = 22416;
const NORMAL_MOBS: [i32; 4] = [22413, 22415, 22414, 22416];
const KESMA: i32 = 25956;
const PRAIS: i32 = 25957;
const VIRA: i32 = 25958;
const HEEDER: i32 = 25959;
const HEARAK: i32 = 25960;
const INTERMEDIATE_BOSSES: [i32; 5] = [KESMA, PRAIS, VIRA, HEEDER, HEARAK];
const BALOK1: i32 = 29157;
const BALOK2: i32 = 29161;
const BALOK3: i32 = 29165;
const LORD_BALOK: i32 = 29169;
const FINAL_BOSSES: [i32; 4] = [BALOK1, BALOK2, BALOK3, LORD_BALOK];

const KESMA_LOC: (i32, i32, i32, i32) = (-17370, 184479, -3991, 49942);
const PRAIS_LOC: (i32, i32, i32, i32) = (-21765, 178790, -4077, 7662);
const VIRA_LOC: (i32, i32, i32, i32) = (-21375, 182516, -3969, 58095);
const HEEDER_LOC: (i32, i32, i32, i32) = (-15210, 178553, -4277, 25134);
const HEARAK_LOC: (i32, i32, i32, i32) = (-13947, 181909, -4348, 32883);
const BALOK_LOC: (i32, i32, i32, i32) = (-18392, 181079, -3845, 48678);

/// The battle zone, by name.
const BATTLE_ZONE: &str = "balok_area";
/// The mobs' spawn template.
const BATTLEGROUND: &str = "BalokBattleground";
/// `GlobalVariablesManager.BALOK_REMAIN_TIME`.
pub(crate) const REMAIN_TIME_VAR: &str = "BALOK_REMAIN_TIME";
/// `PlayerVariables.BALOK_AVAILABLE_REWARD`.
pub(crate) const AVAILABLE_REWARD_VAR: &str = "BALOK_AVAILABLE_REWARD";

const BATTLE_TIME: i64 = 1_800_000;
const PREPARATION_TIME: i64 = 1_200_000;
const REWARD_TIME: i64 = 2_400_000;

/// `NpcStringId.S1_HAS_OBTAINED_SCROLL_ENCHANT_WEAPON` / `_ARMOR`.
const OBTAINED_WEAPON_SCROLL: i32 = 1_804_489;
const OBTAINED_ARMOR_SCROLL: i32 = 1_804_490;
/// `ExShowScreenMessage.BOTTOM_RIGHT`.
const BOTTOM_RIGHT: i32 = 8;

/// `ExBalrogWarTeleport.BALOK_LOCATION` and `TELEPORT_COST`.
pub(crate) const TELEPORT_LOCATION: (i32, i32, i32) = (-18414, 180442, -3862);
pub(crate) const TELEPORT_COST: i64 = 50_000;

/// The script's fields and the manager's.
#[derive(Debug)]
pub struct BalokBattle {
    // `BattleWithBalokManager`.
    /// `_playerPoints`: `(object id, points)`, in first-scored order.
    pub player_points: Vec<(i32, i32)>,
    pub in_battle: bool,
    pub reward: i32,
    pub manager_points: i32,
    pub manager_stage: i32,
    // The script.
    pub status: i32,
    pub stage: i32,
    pub global_points: i32,
    pub midboss_defeat_count: i32,
    /// Kesma, Prais, Vira, Hearak, Heeder: the order the boss window shows.
    pub boss_states: [i32; 5],
    pub final_type: i32,
    pub final_status: i32,
    pub in_progress: bool,
    pub balok_killed: bool,
    pub first_wave_killed: bool,
    pub second_wave_killed: bool,
    pub mid_first_spawn: bool,
    pub mid_second_spawn: bool,
    pub first_kill_id: i32,
    /// `_rewardTask`'s id: the pending 30-minute end, 0 for none.
    pub reward_task: u64,
    next_task: u64,
    /// `BOSS_SPAWNED`.
    pub bosses: Vec<i32>,
}

impl Default for BalokBattle {
    fn default() -> Self {
        Self {
            player_points: Vec::new(),
            in_battle: false,
            reward: 0,
            manager_points: 0,
            manager_stage: 0,
            status: 0,
            stage: 0,
            global_points: 0,
            midboss_defeat_count: 0,
            boss_states: [1, 1, 1, 0, 0],
            final_type: 1,
            final_status: 1,
            in_progress: false,
            balok_killed: false,
            first_wave_killed: false,
            second_wave_killed: false,
            mid_first_spawn: false,
            mid_second_spawn: false,
            first_kill_id: 0,
            reward_task: 0,
            next_task: 0,
            bosses: Vec::new(),
        }
    }
}

/// The index of an intermediate boss in [`BalokBattle::boss_states`].
fn state_index(npc_id: i32) -> Option<usize> {
    match npc_id {
        KESMA => Some(0),
        PRAIS => Some(1),
        VIRA => Some(2),
        HEARAK => Some(3),
        HEEDER => Some(4),
        _ => None,
    }
}

fn schedule(world: &mut World, delay_ms: i64, task: ScheduledTask) {
    world
        .scheduler
        .schedule(world.tick + ms_to_ticks(delay_ms.max(0)), task);
}

/// The script's constructor: the first start at `BalokTime`, today or
/// tomorrow, then every day.
pub(crate) fn schedule_at_boot(world: &mut World, now: i64) {
    let cfg = &world.cfg.grand_boss;
    let day = now.div_euclid(crate::game_loop::time::MILLIS_PER_DAY);
    let mut start = day * crate::game_loop::time::MILLIS_PER_DAY
        + i64::from(cfg.balok_hour) * crate::game_loop::time::MILLIS_PER_HOUR
        + i64::from(cfg.balok_minute) * crate::game_loop::time::MILLIS_PER_MINUTE;
    if start < now {
        start += crate::game_loop::time::MILLIS_PER_DAY;
    }
    schedule(world, start - now, ScheduledTask::BalokStart);
}

fn broadcast_sm(world: &World, id: i16) {
    world.broadcast_to_all_online(&sp::system_message_with(id, &[]));
}

fn hud(world: &World, now: i64) -> Vec<u8> {
    let remain = global_vars::get_i64(world, REMAIN_TIME_VAR, 0);
    let b = &world.balok;
    sp::balrog_war_hud(b.status, b.stage, ((remain - now) / 1000) as i32)
}

fn broadcast_hud(world: &World, now: i64) {
    world.broadcast_to_all_online(&hud(world, now));
}

fn broadcast_boss_info(world: &World) {
    let b = &world.balok;
    world.broadcast_to_all_online(&sp::balrog_war_boss_info(&sp::BalrogBossInfoView {
        final_boss_id: b.final_type,
        final_state: b.final_status,
        boss_states: b.boss_states,
        global_points: i64::from(b.manager_points),
        global_stage: b.manager_stage,
    }));
}

/// `BALOK_BATTLE_ZONE.broadcastPacket`.
fn broadcast_to_zone(world: &World, pkt: &[u8]) {
    let Some(zone) = world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == BATTLE_ZONE)
    else {
        return;
    };
    for oid in world.in_game_player_oids() {
        if helpers::in_zone(world, oid, zone) {
            helpers::send_to_player(world, oid, pkt.to_vec());
        }
    }
}

fn add_spawn(
    world: &mut World,
    npc_id: i32,
    (x, y, z, heading): (i32, i32, i32, i32),
) -> Option<i32> {
    let oid = crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, heading)?;
    crate::game_loop::npc::introduce_npc(world, oid);
    Some(oid)
}

fn battleground_groups(world: &World) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (spawn_idx, template) in world.data.spawn_data.spawns.iter().enumerate() {
        if template.name.as_deref() == Some(BATTLEGROUND) {
            for group_idx in 0..template.groups.len() {
                out.push((spawn_idx, group_idx));
            }
        }
    }
    out
}

/// `startEvent`, every day.
pub(crate) fn handle_start(world: &mut World) {
    handle_start_at(world, commons::util::now_millis());
    schedule(
        world,
        crate::game_loop::time::MILLIS_PER_DAY,
        ScheduledTask::BalokStart,
    );
}

pub(crate) fn handle_start_at(world: &mut World, now: i64) {
    global_vars::set(world, REMAIN_TIME_VAR, now + PREPARATION_TIME);
    world.balok.manager_stage = world.balok.stage;
    world.balok.in_progress = true;
    // `inPreparation`.
    world.balok.status = 1;
    world.broadcast_to_all_online(&sp::balrog_war_hud(
        1,
        0,
        ((global_vars::get_i64(world, REMAIN_TIME_VAR, 0) - now) / 1000) as i32,
    ));
    broadcast_sm(world, sm_ids::THE_BOSS_EXTERMINATION_STARTS_IN_20_MIN);
    schedule(world, 600_000, ScheduledTask::BalokPreparation10);
}

/// `inPreparation10`.
pub(crate) fn handle_preparation_10(world: &mut World) {
    broadcast_sm(world, sm_ids::THE_BOSS_EXTERMINATION_STARTS_IN_10_MIN);
    schedule(world, 540_000, ScheduledTask::BalokPreparationSoon);
}

/// `inPreparationSoon`.
pub(crate) fn handle_preparation_soon(world: &mut World) {
    broadcast_sm(world, sm_ids::THE_BOSS_EXTERMINATION_IS_ABOUT_TO_BEGIN);
    schedule(world, 60_000, ScheduledTask::BalokSpawnMobs);
}

/// `startSpawnMobs`.
pub(crate) fn handle_spawn_mobs(world: &mut World) {
    handle_spawn_mobs_at(world, commons::util::now_millis());
}

pub(crate) fn handle_spawn_mobs_at(world: &mut World, now: i64) {
    global_vars::remove(world, REMAIN_TIME_VAR);
    world.balok.stage = 1;
    world.balok.status = 2;
    world.balok.in_battle = true;
    global_vars::set(world, REMAIN_TIME_VAR, now + BATTLE_TIME);
    broadcast_sm(
        world,
        sm_ids::MONSTERS_ARE_SPAWNING_ON_THE_BOSS_EXTERMINATION_BATTLEFIELD,
    );
    broadcast_hud(world, now);
    for (spawn_idx, group_idx) in battleground_groups(world) {
        world
            .spawn_respawn_overrides
            .remove(&(spawn_idx, group_idx));
        for oid in crate::game_loop::npc::spawn_scripts::spawn_group(world, spawn_idx, group_idx) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
    world.balok.next_task += 1;
    world.balok.reward_task = world.balok.next_task;
    let id = world.balok.reward_task;
    schedule(world, BATTLE_TIME, ScheduledTask::BalokFinish { id });
}

/// `_rewardTask` firing, unless cancelled.
pub(crate) fn handle_finish(world: &mut World, id: u64) {
    if world.balok.reward_task == id {
        finish_and_reward(world, commons::util::now_millis());
    }
}

fn spawn_first_wave(world: &mut World) {
    let b = &world.balok;
    if b.mid_first_spawn || b.first_wave_killed {
        return;
    }
    for (id, loc) in [(KESMA, KESMA_LOC), (PRAIS, PRAIS_LOC), (VIRA, VIRA_LOC)] {
        if let Some(oid) = add_spawn(world, id, loc) {
            world.balok.bosses.push(oid);
        }
    }
    world.balok.mid_first_spawn = true;
    broadcast_to_zone(
        world,
        &sp::system_message_with(sm_ids::THREE_INTERMEDIATE_BOSSES_HAVE_SPAWNED, &[]),
    );
    broadcast_boss_info(world);
}

fn spawn_second_wave(world: &mut World) {
    let b = &world.balok;
    if b.mid_second_spawn || b.second_wave_killed {
        return;
    }
    for (id, loc) in [(HEARAK, HEARAK_LOC), (HEEDER, HEEDER_LOC)] {
        if let Some(oid) = add_spawn(world, id, loc) {
            world.balok.bosses.push(oid);
        }
    }
    world.balok.mid_second_spawn = true;
    world.balok.boss_states[3] = 1;
    world.balok.boss_states[4] = 1;
    broadcast_to_zone(
        world,
        &sp::system_message_with(sm_ids::TWO_INTERMEDIATE_BOSSES_HAVE_SPAWNED, &[]),
    );
    broadcast_boss_info(world);
}

/// `bypassRandomStage`.
fn bypass_random_stage(world: &mut World, now: i64) {
    if !world.balok.mid_second_spawn && world.roll(100) < 3 {
        final_boss_plus(world, now);
        world.balok.stage = 5;
    } else {
        final_boss(world, now);
        world.balok.stage = 4;
    }
    world.balok.bosses.clear();
    world.balok.second_wave_killed = true;
    world.balok.manager_stage = world.balok.stage;
    broadcast_hud(world, now);
    broadcast_boss_info(world);
}

/// `interBossesStatus`.
fn inter_bosses_status(world: &mut World) {
    if world.balok.midboss_defeat_count == 3 || world.balok.midboss_defeat_count == 5 {
        world.balok.first_wave_killed = true;
    }
    if world.balok.stage < 4 {
        broadcast_boss_info(world);
    }
}

/// `spawnBalok`.
fn spawn_balok(world: &mut World) {
    let random = world.roll(100);
    let balok = if random < 50 {
        BALOK3
    } else if random < 75 {
        BALOK2
    } else {
        BALOK1
    };
    world.balok.final_type = balok;
    if let Some(oid) = add_spawn(world, balok, BALOK_LOC) {
        world.balok.bosses.push(oid);
    }
    world.balok.final_status = 1;
    broadcast_sm(world, sm_ids::THE_FINAL_BOSS_HAS_APPEARED);
    broadcast_boss_info(world);
}

/// `finalBoss`.
fn final_boss(world: &mut World, now: i64) {
    let b = &world.balok;
    if (b.stage == 4 && b.midboss_defeat_count == 5 && b.first_kill_id == KESMA)
        || b.global_points > 1_500_000
    {
        final_boss_plus(world, now);
    } else {
        spawn_balok(world);
    }
}

/// `finalBossPlus`: Lord Balok, whom nothing tracks.
fn final_boss_plus(world: &mut World, now: i64) {
    world.balok.stage = 5;
    world.balok.final_type = LORD_BALOK;
    world.balok.final_status = 1;
    broadcast_hud(world, now);
    broadcast_sm(world, sm_ids::QUEEN_ISTINA_IS_HERE);
    add_spawn(world, LORD_BALOK, BALOK_LOC);
    broadcast_boss_info(world);
}

/// `rewardType`.
fn reward_type(world: &mut World) {
    let b = &world.balok;
    let mut reward = -1;
    if b.stage < 4 {
        reward = 91641;
    }
    if b.stage <= 5 && !b.balok_killed {
        reward = 91641;
    }
    if b.stage == 5 && b.balok_killed {
        reward = 97087;
    }
    if b.stage == 4 && b.balok_killed {
        reward = 97075 + world.roll(12);
    }
    world.balok.reward = reward;
}

fn give(world: &mut World, oid: i32, item_id: i32, count: i64) {
    if let Some(client_id) = world.clients.client_of_player(oid) {
        inventory::give_item_with_earned_message(world, client_id, oid, item_id, count);
    }
}

fn player_name(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

/// `lastHitRewardMonsters`.
fn last_hit_reward_monsters(world: &mut World, oid: i32) {
    let rnd = world.roll(100);
    let (reward, msg) = if rnd < 5 {
        (33809, OBTAINED_WEAPON_SCROLL)
    } else if rnd < 15 {
        (729, OBTAINED_WEAPON_SCROLL)
    } else {
        (730, OBTAINED_ARMOR_SCROLL)
    };
    let name = player_name(world, oid);
    broadcast_to_zone(
        world,
        &sp::ex_show_screen_message_npc_string(msg, BOTTOM_RIGHT, 10_000, &[&name]),
    );
    give(world, oid, reward, 1);
}

/// `lastHitRewardBalok`.
fn last_hit_reward_balok(world: &mut World, oid: i32) {
    give(world, oid, 33809, 1);
    let name = player_name(world, oid);
    broadcast_to_zone(
        world,
        &sp::ex_show_screen_message_npc_string(
            OBTAINED_WEAPON_SCROLL,
            BOTTOM_RIGHT,
            10_000,
            &[&name],
        ),
    );
}

/// `addPointsForPlayer`.
fn add_points(world: &mut World, oid: i32, points: i32) {
    let list = &mut world.balok.player_points;
    match list.iter_mut().find(|(o, _)| *o == oid) {
        Some(entry) => entry.1 += points,
        None => list.push((oid, points)),
    }
}

/// `getMonsterPoints`: absent players enter with 0.
pub(crate) fn monster_points(world: &mut World, oid: i32) -> i32 {
    let list = &mut world.balok.player_points;
    match list.iter().find(|(o, _)| *o == oid) {
        Some(&(_, p)) => p,
        None => {
            list.push((oid, 0));
            0
        }
    }
}

/// `getTopPlayers` with no limit: by points, highest first.
fn ranked(world: &World) -> Vec<(i32, i32)> {
    let mut list = world.balok.player_points.clone();
    list.sort_by_key(|&(_, p)| std::cmp::Reverse(p));
    list
}

/// The script's `onKill`, for its NPCs; `player` is the acting player.
pub(crate) fn on_kill(world: &mut World, player: i32, npc_id: i32) {
    on_kill_at(world, player, npc_id, commons::util::now_millis());
}

pub(crate) fn on_kill_at(world: &mut World, player: i32, npc_id: i32, now: i64) {
    let watched = NORMAL_MOBS.contains(&npc_id)
        || INTERMEDIATE_BOSSES.contains(&npc_id)
        || FINAL_BOSSES.contains(&npc_id);
    if !watched {
        return;
    }
    if NORMAL_MOBS.contains(&npc_id) {
        let per = world.cfg.grand_boss.balok_points_per_monster;
        let points = if npc_id == SCORPION { per * 10 } else { per };
        add_points(world, player, points);
        world.balok.global_points += points;
        world.balok.manager_points = world.balok.global_points;
    }
    if INTERMEDIATE_BOSSES.contains(&npc_id) && world.balok.first_kill_id == 0 {
        world.balok.first_kill_id = npc_id;
    }
    if FINAL_BOSSES.contains(&npc_id) {
        broadcast_sm(
            world,
            if world.balok.stage == 5 {
                sm_ids::YOU_HAVE_WON_THE_BATTLE_WITH_QUEEN_ISTINA
            } else {
                sm_ids::YOU_HAVE_WON_THE_BOSS_BATTLE
            },
        );
        world.balok.final_status = 2;
        world.balok.balok_killed = true;
        last_hit_reward_balok(world, player);
        finish_and_reward(world, now);
    }
    if let Some(i) = state_index(npc_id) {
        // `addMidbossDefeatCount`.
        world.balok.midboss_defeat_count += 1;
        broadcast_boss_info(world);
        world.balok.boss_states[i] = 2;
        inter_bosses_status(world);
        last_hit_reward_monsters(world, player);
    }
    if world.balok.stage == 1 && world.balok.global_points >= 250_000 {
        world.balok.stage = 2;
        world.balok.manager_stage = 2;
        broadcast_hud(world, now);
        broadcast_boss_info(world);
    }
    let b = &world.balok;
    if b.stage == 2 && b.global_points >= 320_000 && !b.first_wave_killed && !b.mid_first_spawn {
        spawn_first_wave(world);
    }
    let b = &world.balok;
    if b.stage == 2 && b.midboss_defeat_count == 3 && b.first_wave_killed {
        world.balok.stage = 3;
        world.balok.bosses.clear();
        world.balok.manager_stage = 3;
        broadcast_hud(world, now);
        broadcast_boss_info(world);
    }
    let b = &world.balok;
    if b.stage == 3 && b.global_points >= 800_000 && !b.second_wave_killed && !b.mid_second_spawn {
        spawn_second_wave(world);
        world.balok.manager_stage = world.balok.stage;
        broadcast_hud(world, now);
        broadcast_boss_info(world);
    }
    if world.balok.stage == 3 && world.balok.midboss_defeat_count == 5 {
        world.balok.stage = 4;
        world.balok.bosses.clear();
        world.balok.second_wave_killed = true;
        world.balok.manager_stage = 4;
        final_boss(world, now);
        broadcast_hud(world, now);
        broadcast_boss_info(world);
    }
    if world.balok.stage == 1 && world.balok.global_points < 3000 && world.roll(5000) < 10 {
        bypass_random_stage(world, now);
    }
}

/// `finishAndReward`.
pub(crate) fn finish_and_reward(world: &mut World, now: i64) {
    world.balok.status = 3;
    reward_type(world);
    global_vars::set(world, REMAIN_TIME_VAR, now + REWARD_TIME);
    for key in battleground_groups(world) {
        world.spawn_respawn_overrides.insert(key, (0, 0));
        crate::game_loop::npc::spawn_scripts::despawn_group(world, key.0, key.1);
    }
    for oid in std::mem::take(&mut world.balok.bosses) {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
    broadcast_hud(world, now);
    if !world.balok.balok_killed && world.balok.stage == 4 {
        world.balok.final_status = 3;
        broadcast_sm(world, sm_ids::YOU_HAVE_LOST_THE_BOSS_BATTLE);
    }
    if !world.balok.balok_killed && world.balok.stage == 5 {
        world.balok.final_status = 3;
        broadcast_sm(world, sm_ids::YOU_HAVE_LOST_THE_BATTLE_WITH_QUEEN_ISTINA);
    }
    let late = world.balok.stage >= 3 && world.balok.global_points >= 800_000;
    for (i, s) in world.balok.boss_states.iter_mut().enumerate() {
        if *s != 2 && (i < 3 || late) {
            *s = 3;
        }
    }
    inter_bosses_status(world);
    broadcast_boss_info(world);
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        if monster_points(world, oid) < 1000 {
            return;
        }
        if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
            vars.set_int(AVAILABLE_REWARD_VAR, 1);
        }
    }
    world.balok.reward_task = 0;
    schedule(world, REWARD_TIME, ScheduledTask::BalokRankingReward);
}

/// `topRankingRewardFinish`: `sendRankingReward`, then the clock cleared.
pub(crate) fn handle_ranking_reward(world: &mut World) {
    for (oid, _) in ranked(world).into_iter().take(30) {
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            oid,
            "Battle with Balok Ranker Special Reward".to_string(),
            "A special Reward given to rankers who contributed greatly in the balok Battle."
                .to_string(),
            crate::model::mail::MailType::BalokRankingReward,
            (91690, 100),
        );
    }
    global_vars::remove(world, REMAIN_TIME_VAR);
}

/// The `ON_PLAYER_LOGIN` listener: during a battle day, the HUD, and the
/// boss window to everyone.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    if !world.balok.in_progress {
        return;
    }
    helpers::send_to_player(world, oid, hud(world, commons::util::now_millis()));
    broadcast_boss_info(world);
}

/// `ExBalrogWarShowUI`.
pub(crate) fn handle_show_ui(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let points = monster_points(world, oid);
    let rank = if points < 1 {
        0
    } else {
        ranked(world)
            .iter()
            .position(|&(o, _)| o == oid)
            .map_or(0, |i| i as i32 + 1)
    };
    let active = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(AVAILABLE_REWARD_VAR, 0));
    let pkt = sp::balrog_war_show_ui(
        rank,
        points,
        i64::from(world.balok.manager_points),
        active,
        world.balok.reward,
    );
    helpers::send_to_player(world, oid, pkt);
}

/// `ExBalrogWarShowRanking`: the top 150, during a battle.
pub(crate) fn handle_show_ranking(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !world.balok.in_battle {
        return;
    }
    let rows: Vec<(i32, String, i32)> = ranked(world)
        .into_iter()
        .take(150)
        .enumerate()
        .map(|(i, (o, p))| {
            (
                i as i32 + 1,
                crate::game_loop::mail::char_name_by_id(world, o),
                p,
            )
        })
        .collect();
    helpers::send_to_player(world, oid, sp::balrog_war_show_ranking(&rows));
}

/// `ExBalrogWarGetReward`.
pub(crate) fn handle_get_reward(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let available = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(AVAILABLE_REWARD_VAR, 0));
    if available != 1 {
        return;
    }
    let count = if world.balok.manager_stage < 4 { 30 } else { 1 };
    let reward = world.balok.reward;
    inventory::give_item_with_earned_message(world, client_id, oid, reward, count);
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
        vars.set_int(AVAILABLE_REWARD_VAR, -1);
    }
    helpers::send_to_player(world, oid, sp::balrog_war_get_reward(true));
}
