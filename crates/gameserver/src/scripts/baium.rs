//! `ai/bosses/Baium`: Baium on the Tower of Insolence rooftop.
//!
//! At rest Baium is a stone statue (29025). A Blooded Fabric bearer crosses
//! through the Angelic Vortex (31862) and wakes him (`WAKE_UP`). The live
//! boss (29020) rises through a short scene: a pose, an earthquake, a second
//! pose, the waker pulled to his feet and struck with Baium's Gift. Then his
//! five Archangels join and the fight starts.
//!
//! - **Status ladder**: ALIVE 0 (statue), WAITING 1 (folded to ALIVE at
//!   boot), IN_FIGHT 2, DEAD 3.
//! - **Threat**: a three-slot table on the boss (`c_quest`/`i_quest`) fed by
//!   hits (weighted by HP band, melee ×1000) and by creatures he sees
//!   (clerics weigh more as he weakens). His skill ladder widens as he
//!   weakens.
//! - **Archangels** re-pick a target every 5 s: the most hated player still
//!   on the rooftop, else the first living playable within 1000, else they
//!   regroup on Baium.
//! - **Inactivity**: every minute, 30 minutes without a hit sends everyone
//!   home and puts the statue back. After 5 minutes without a hit, below
//!   75% HP, he heals himself.
//! - **Death** (killer on the rooftop): DEAD, the exit cube for 15 minutes,
//!   the respawn window from `GrandBoss.ini`, and the rooftop cleared when
//!   the cube goes.
//!
//! # Java quirks kept
//!
//! - `onKill` does nothing when the killer is outside zone 70051: no DEAD
//!   status, no cube, no respawn timer, so the status stays IN_FIGHT.
//! - The kill cancels the archangels' SELECT_TARGET beat, so they stay on
//!   the rooftop until CLEAR_ZONE 15 minutes later.
//! - An archangel standing within 40 of Baium with nobody to fight turns on
//!   Baium himself (`addDamageHate(_baiumInstance, 0, 999)`).
//! - `onCreatureSee` feeds the threat table with every creature on the
//!   rooftop, archangels included.
//! - `manageSkills` acts on the slot with the most threat even when every
//!   slot reads 0, as long as the creature in it lives.
//! - The ≤25% skill ladder repeats the 25–50% one.
//! - The SELECT_TARGET playable pick takes the first in range (Java's region
//!   walk order); the port's scan reports players only, so a summon is never
//!   picked (Java's `asPlayer()` of a summon would be null anyway).

use crate::game_loop::npc::bosses::{boss_threat, grand_boss};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::combat::CoreAiDisabled;
use crate::model::components::stats::Vitals;

pub(crate) const BAIUM: i32 = 29020;
const BAIUM_STONE: i32 = 29025;
const ANGELIC_VORTEX: i32 = 31862;
const ARCHANGEL: i32 = 29021;
const TELEPORT_CUBE: i32 = 31842;
const BLOODED_FABRIC: i32 = 4295;

const BAIUM_ATTACK: i32 = 4127;
const ENERGY_WAVE: i32 = 4128;
const EARTHQUAKE: i32 = 4129;
const THUNDERBOLT: i32 = 4130;
const GROUP_HOLD: i32 = 4131;
const SPEAR_ATTACK: i32 = 4132;
const ANGEL_HEAL: i32 = 4133;
const HEAL_OF_BAIUM: i32 = 4135;
const BAIUM_PRESENT: i32 = 4136;

const BAIUM_RIM_ZONE: i32 = 70051;

const ALIVE: i32 = 0;
const WAITING: i32 = 1;
const IN_FIGHT: i32 = 2;
const DEAD: i32 = 3;

const CHECK_ATTACK_MS: u64 = 60_000;
const INACTIVITY_LIMIT_MS: i64 = 1_800_000;
const HEAL_IDLE_MS: i64 = 300_000;
const TELEPORT_CUBE_LIFETIME_MS: u64 = 900_000;
const SELECT_TARGET_MS: u64 = 5000;
const PLAYER_PORT_RADIUS: f64 = 16000.0;

const BAIUM_GIFT: (i32, i32, i32) = (115910, 17337, 10105);
const BAIUM_SPAWN: (i32, i32, i32, i32) = (116033, 17447, 10107, 40188);
const TELEPORT_CUBE_LOC: (i32, i32, i32, i32) = (115017, 15549, 10090, 0);
const TELEPORT_IN: (i32, i32, i32) = (114077, 15882, 10078);
const TELEPORT_OUT: [(i32, i32, i32); 3] = [
    (108784, 16000, -4928),
    (113824, 10448, -5164),
    (115488, 22096, -5168),
];
const ARCHANGEL_SPAWNS: [(i32, i32, i32, i32); 5] = [
    (115792, 16608, 10136, 0),
    (115168, 17200, 10136, 0),
    (115780, 15564, 10136, 13620),
    (114880, 16236, 10136, 5400),
    (114239, 17168, 10136, -1992),
];

/// `HOW_DARE_YOU_WAKE_ME_UP_NOW_YOU_SHALL_DIE`.
const HOW_DARE_YOU_WAKE_ME: i32 = 22937;
/// `NOT_EVEN_THE_GODS_THEMSELVES_COULD_TOUCH_ME_BUT_YOU_S1_YOU_DARE_CHALLENGE_ME_IGNORANT_MORTAL`.
const NOT_EVEN_THE_GODS: i32 = 1000521;

/// The script's fields.
#[derive(Debug, Default)]
pub struct BaiumState {
    /// `_baiumInstance`.
    pub baium: Option<i32>,
    /// `_lastAttackTime` (wall clock, ms).
    pub last_attack_time: i64,
}

fn status(ctx: &QuestCtx) -> i32 {
    grand_boss::status(ctx.world, BAIUM).unwrap_or(-1)
}

fn set_status(ctx: &mut QuestCtx, status: i32) {
    grand_boss::set_status(ctx.world, BAIUM, status);
}

fn is_dead(ctx: &QuestCtx, oid: i32) -> bool {
    ctx.world
        .objects
        .get_component::<Vitals>(&oid)
        .is_none_or(|v| v.dead)
}

fn in_zone(ctx: &QuestCtx, oid: i32) -> bool {
    let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, oid) else {
        return false;
    };
    ctx.world
        .data
        .zone_data
        .by_id(BAIUM_RIM_ZONE)
        .is_some_and(|zone| zone.contains(x, y, z))
}

fn dist3d(ctx: &QuestCtx, a: i32, b: i32) -> Option<f64> {
    let (ax, ay, az) = crate::game_loop::space::position::pos_of(ctx.world, a)?;
    let (bx, by, bz) = crate::game_loop::space::position::pos_of(ctx.world, b)?;
    Some(crate::geo::distance::dist3d_xyz(ax, ay, az, bx, by, bz))
}

fn zone_broadcast(ctx: &QuestCtx, pkt: &[u8]) {
    crate::game_loop::space::zones::broadcast_to_zone(ctx.world, BAIUM_RIM_ZONE, pkt);
}

fn spawn_stone(ctx: &mut QuestCtx) {
    ctx.add_spawn(BAIUM_STONE, BAIUM_SPAWN, false, 0, 0);
}

fn spawn_archangels(ctx: &mut QuestCtx) {
    for loc in ARCHANGEL_SPAWNS {
        if let Some(angel) = ctx.add_spawn(ARCHANGEL, loc, false, 0, 0) {
            ctx.start_quest_timer_for("SELECT_TARGET", SELECT_TARGET_MS, angel, 0, false);
        }
    }
}

/// `addAttackPlayerDesire(npc, target)`: hate 999, run, attack.
fn add_attack_player_desire(ctx: &mut QuestCtx, npc: i32, target: i32) {
    ctx.npc_add_damage_hate(npc, target, 0.0, 999.0);
    ctx.npc_set_running(npc);
    crate::game_loop::npc::ai::set_attack_intention(ctx.world, npc);
}

fn clear_aggro_list(ctx: &mut QuestCtx, npc: i32) {
    if let Some(aggro) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::AggroList>(&npc)
    {
        aggro.0.clear();
    }
}

fn most_hated(ctx: &QuestCtx, npc: i32) -> Option<i32> {
    ctx.world
        .objects
        .get_component::<crate::model::npc::AggroList>(&npc)
        .and_then(|a| a.most_hated())
}

/// `getRandomPlayer`: the first living player within 2000 on the rooftop.
fn random_player(ctx: &QuestCtx, npc: i32) -> Option<i32> {
    crate::game_loop::space::zones::players_in_zone(ctx.world, BAIUM_RIM_ZONE)
        .into_iter()
        .find(|&p| !is_dead(ctx, p) && dist3d(ctx, npc, p).is_some_and(|d| d <= 2000.0))
}

fn set_random_walking(ctx: &mut QuestCtx, npc: i32, on: bool) {
    ctx.world.objects.add_components(
        &npc,
        crate::game_loop::npc::spawn_scripts::SpawnActivity {
            random_walk: on,
            random_animation: true,
        },
    );
}

/// `EXIT`: one of three surface points, jittered by up to 100.
fn exit(ctx: &mut QuestCtx, player: i32) {
    let idx = ctx.world.roll(TELEPORT_OUT.len() as i32) as usize;
    let (x, y, z) = TELEPORT_OUT[idx];
    let dx = ctx.world.roll(100);
    let dy = ctx.world.roll(100);
    crate::game_loop::combat::death::teleport_player(ctx.world, player, x + dx, y + dy, z);
}

/// `player.sendMessage(...)`.
fn admin_message(ctx: &mut QuestCtx, player: i32, text: &str) {
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

fn clear_status(ctx: &mut QuestCtx) {
    set_status(ctx, ALIVE);
    spawn_stone(ctx);
}

/// `CLEAR_ZONE`: npcs on the rooftop go, players are sent to the surface.
fn clear_zone(ctx: &mut QuestCtx) {
    let mut npcs = Vec::new();
    ctx.world
        .objects
        .for_each_mut::<&crate::model::npc::Npc>(|n| npcs.push(n.object_id));
    for npc in npcs {
        if in_zone(ctx, npc) {
            ctx.delete_npc_of(npc);
        }
    }
    for player in crate::game_loop::space::zones::players_in_zone(ctx.world, BAIUM_RIM_ZONE) {
        exit(ctx, player);
    }
}

/// `SELECT_TARGET` for one archangel.
fn select_target(ctx: &mut QuestCtx, angel: i32) {
    let baium = ctx.world.baium.baium;
    let Some(baium) = baium.filter(|&b| !is_dead(ctx, b)) else {
        ctx.delete_npc_of(angel);
        return;
    };
    let target = ctx.target_of(angel);
    let hated = most_hated(ctx, angel);
    let is_player = |ctx: &QuestCtx, oid: i32| {
        ctx.world
            .objects
            .has_component::<crate::model::Player>(&oid)
    };
    if let Some(hated) = hated.filter(|&h| is_player(ctx, h) && in_zone(ctx, h)) {
        if target != Some(hated) {
            clear_aggro_list(ctx, angel);
        }
        add_attack_player_desire(ctx, angel, hated);
    } else {
        let candidate = crate::game_loop::space::zones::players_in_zone(ctx.world, BAIUM_RIM_ZONE)
            .into_iter()
            .find(|&p| !is_dead(ctx, p) && dist3d(ctx, angel, p).is_some_and(|d| d <= 1000.0));
        if let Some(candidate) = candidate {
            if target != Some(candidate) {
                clear_aggro_list(ctx, angel);
            }
            add_attack_player_desire(ctx, angel, candidate);
        } else if dist3d(ctx, angel, baium).is_some_and(|d| d <= 40.0) {
            if target != Some(baium) {
                clear_aggro_list(ctx, angel);
            }
            ctx.npc_set_running(angel);
            ctx.npc_add_damage_hate(angel, baium, 0.0, 999.0);
            crate::game_loop::npc::ai::set_attack_intention(ctx.world, angel);
        } else {
            ctx.npc_start_follow(angel, baium);
        }
    }
    ctx.start_quest_timer_for("SELECT_TARGET", SELECT_TARGET_MS, angel, 0, false);
}

/// `manageSkills`.
fn manage_skills(ctx: &mut QuestCtx, npc: i32) {
    if ctx.is_casting_now(npc)
        || ctx.world.objects.has_component::<CoreAiDisabled>(&npc)
        || !crate::game_loop::combat::has_attack_stance(ctx.world, npc)
    {
        return;
    }
    let mut slots = ctx
        .world
        .objects
        .get_component::<boss_threat::BossThreat>(&npc)
        .map(|t| t.slots)
        .unwrap_or_default();
    for slot in slots.iter_mut() {
        let gone = slot.0 == 0
            || is_dead(ctx, slot.0)
            || dist3d(ctx, npc, slot.0).is_none_or(|d| d > 9000.0);
        if gone {
            slot.1 = 0;
        }
    }
    // `getIndexOfMaxValue`: the first of the largest.
    let mut max_index = 0;
    for i in 1..3 {
        if slots[i].1 > slots[max_index].1 {
            max_index = i;
        }
    }
    let primary = slots[max_index].0;
    if slots[max_index].1 > 0 && ctx.world.roll(100) < 70 {
        slots[max_index].1 = 500;
    }
    if let Some(t) = ctx
        .world
        .objects
        .get_component_mut::<boss_threat::BossThreat>(&npc)
    {
        t.slots = slots;
    }
    if primary == 0 || is_dead(ctx, primary) {
        return;
    }
    let ratio = crate::game_loop::helpers::hp_pair(ctx.world, npc)
        .map_or(1.0, |(cur, max)| if max > 0.0 { cur / max } else { 1.0 });
    let pool: &[i32] = if ratio > 0.75 {
        &[ENERGY_WAVE, EARTHQUAKE]
    } else if ratio > 0.5 {
        &[GROUP_HOLD, ENERGY_WAVE, EARTHQUAKE]
    } else {
        &[THUNDERBOLT, GROUP_HOLD, ENERGY_WAVE, EARTHQUAKE]
    };
    let mut skill = BAIUM_ATTACK;
    for &s in pool {
        if ctx.world.roll(100) < 10 {
            skill = s;
            break;
        }
    }
    ctx.npc_cast(npc, primary, skill, 1);
}

/// `refreshAiParams(attacker, npc, damage, aggro)`.
fn refresh_ai_params(ctx: &mut QuestCtx, npc: i32, attacker: i32, damage: i32, aggro: i32) {
    boss_threat::refresh_threat(ctx.world, npc, attacker, damage, aggro);
}

/// `ai/bosses/Baium/Baium`.
pub struct Baium;

impl QuestScript for Baium {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Baium"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Baium"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANGELIC_VORTEX, TELEPORT_CUBE, BAIUM_STONE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANGELIC_VORTEX, TELEPORT_CUBE, BAIUM_STONE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ANGELIC_VORTEX]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BAIUM, ARCHANGEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BAIUM]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[BAIUM]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[BAIUM]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        let Some(row) = ctx.world.grand_bosses.get(&BAIUM).cloned() else {
            return;
        };
        match row.status {
            WAITING => set_status(ctx, ALIVE),
            ALIVE => spawn_stone(ctx),
            IN_FIGHT => {
                let loc = (row.loc_x, row.loc_y, row.loc_z, row.heading);
                let Some(baium) = ctx.add_spawn(BAIUM, loc, false, 0, 0) else {
                    return;
                };
                ctx.world.baium.baium = Some(baium);
                grand_boss::restore_hp_mp(ctx.world, BAIUM, baium);
                ctx.world.baium.last_attack_time = ctx.world.now_millis();
                grand_boss::add_boss(ctx.world, BAIUM, baium);
                spawn_archangels(ctx);
                ctx.start_quest_timer_for("CHECK_ATTACK", CHECK_ATTACK_MS, baium, 0, false);
            }
            DEAD => {
                let remaining = row.respawn_time - ctx.world.now_millis();
                if remaining > 0 {
                    ctx.start_quest_timer_for("CLEAR_STATUS", remaining as u64, 0, 0, false);
                } else {
                    clear_status(ctx);
                }
            }
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        let player = ctx.player;
        match event {
            "31862-04.html" => return Some(event.to_string()),
            "ENTER" => {
                let st = status(ctx);
                if st == DEAD {
                    return Some("31862-03.html".to_string());
                } else if st == IN_FIGHT {
                    return Some("31862-02.html".to_string());
                } else if ctx.quest_items_count(BLOODED_FABRIC) == 0 {
                    return Some("31862-01.html".to_string());
                }
                ctx.take_items(BLOODED_FABRIC, 1);
                let (x, y, z) = TELEPORT_IN;
                ctx.teleport_to(x, y, z);
            }
            "EXIT" => {
                if player != 0 {
                    exit(ctx, player);
                }
            }
            "WAKE_UP" => {
                if status(ctx) == ALIVE {
                    set_status(ctx, IN_FIGHT);
                    let baium = ctx.add_spawn(BAIUM, BAIUM_SPAWN, false, 0, 0)?;
                    ctx.world.baium.baium = Some(baium);
                    ctx.world.objects.add_components(&baium, CoreAiDisabled);
                    set_random_walking(ctx, baium, false);
                    grand_boss::add_boss(ctx.world, BAIUM, baium);
                    ctx.world.baium.last_attack_time = ctx.world.now_millis();
                    ctx.start_quest_timer_for("WAKEUP_ACTION", 50, baium, 0, false);
                    ctx.start_quest_timer_for("MANAGE_EARTHQUAKE", 2000, baium, 0, false);
                    ctx.start_quest_timer_for("SOCIAL_ACTION", 10_000, baium, player, false);
                    ctx.start_quest_timer_for("CHECK_ATTACK", CHECK_ATTACK_MS, baium, 0, false);
                    ctx.delete_npc_of(npc);
                }
            }
            "WAKEUP_ACTION" => {
                if npc != 0
                    && let Some(baium) = ctx.world.baium.baium.filter(|&b| !is_dead(ctx, b))
                {
                    zone_broadcast(
                        ctx,
                        &crate::network::server_packets::social_action(baium, 2),
                    );
                }
            }
            "MANAGE_EARTHQUAKE" => {
                if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, npc) {
                    zone_broadcast(
                        ctx,
                        &crate::network::server_packets::earthquake(x, y, z, 40, 10),
                    );
                    zone_broadcast(ctx, &crate::network::server_packets::play_sound("BS02_A"));
                }
            }
            "SOCIAL_ACTION" => {
                if npc != 0 {
                    zone_broadcast(ctx, &crate::network::server_packets::social_action(npc, 3));
                    ctx.start_quest_timer_for("PLAYER_PORT", 6000, npc, player, false);
                }
            }
            "PLAYER_PORT" => {
                if npc != 0 {
                    let near = player != 0
                        && dist3d(ctx, player, npc).is_some_and(|d| d <= PLAYER_PORT_RADIUS);
                    let victim = if near {
                        Some(player)
                    } else {
                        random_player(ctx, npc)
                    };
                    if let Some(victim) = victim {
                        let (x, y, z) = BAIUM_GIFT;
                        crate::game_loop::combat::death::teleport_player(
                            ctx.world, victim, x, y, z,
                        );
                    }
                    ctx.start_quest_timer_for("PLAYER_KILL", 3000, npc, victim.unwrap_or(0), false);
                }
            }
            "PLAYER_KILL" => {
                if npc != 0
                    && player != 0
                    && dist3d(ctx, player, npc).is_some_and(|d| d <= PLAYER_PORT_RADIUS)
                {
                    zone_broadcast(ctx, &crate::network::server_packets::social_action(npc, 1));
                    let name = crate::game_loop::helpers::player_name(ctx.world, player)
                        .unwrap_or_default();
                    crate::game_loop::npc::say::npc_say_param(
                        ctx.world,
                        npc,
                        HOW_DARE_YOU_WAKE_ME,
                        Some(&name),
                    );
                    ctx.npc_cast(npc, player, BAIUM_PRESENT, 1);
                }
                if ctx.world.cfg.grand_boss.baium_recognize_hero {
                    let hero =
                        crate::game_loop::space::zones::players_in_zone(ctx.world, BAIUM_RIM_ZONE)
                            .into_iter()
                            .find(|&p| ctx.world.olympiad.is_hero(p));
                    if let Some(hero) = hero {
                        let name = crate::game_loop::helpers::player_name(ctx.world, hero)
                            .unwrap_or_default();
                        let pkt = crate::network::server_packets::ex_show_screen_message_npc_string(
                            NOT_EVEN_THE_GODS,
                            2,
                            4000,
                            &[&name],
                        );
                        zone_broadcast(ctx, &pkt);
                    }
                }
                ctx.start_quest_timer_for("SPAWN_ARCHANGEL", 8000, npc, player, false);
            }
            "SPAWN_ARCHANGEL" => {
                let baium = ctx.world.baium.baium.filter(|&b| !is_dead(ctx, b))?;
                if status(ctx) != IN_FIGHT {
                    return None;
                }
                ctx.world.objects.remove_component::<CoreAiDisabled>(&baium);
                set_random_walking(ctx, baium, true);
                spawn_archangels(ctx);
                if player != 0 && !is_dead(ctx, player) {
                    add_attack_player_desire(ctx, npc, player);
                } else if let Some(target) = random_player(ctx, npc) {
                    add_attack_player_desire(ctx, npc, target);
                }
            }
            "SELECT_TARGET" => {
                if npc != 0 {
                    select_target(ctx, npc);
                }
            }
            "CHECK_ATTACK" => {
                if npc != 0 {
                    let now = ctx.world.now_millis();
                    let last = ctx.world.baium.last_attack_time;
                    if last + INACTIVITY_LIMIT_MS < now {
                        ctx.cancel_quest_timers("SELECT_TARGET");
                        clear_zone(ctx);
                        spawn_stone(ctx);
                        set_status(ctx, ALIVE);
                    } else {
                        let low = crate::game_loop::helpers::hp_pair(ctx.world, npc)
                            .is_some_and(|(cur, max)| cur < max * 0.75);
                        if last + HEAL_IDLE_MS < now && low {
                            ctx.npc_cast(npc, npc, HEAL_OF_BAIUM, 1);
                        }
                        ctx.start_quest_timer_for("CHECK_ATTACK", CHECK_ATTACK_MS, npc, 0, false);
                    }
                }
            }
            "CLEAR_STATUS" => clear_status(ctx),
            "CLEAR_ZONE" => clear_zone(ctx),
            "RESPAWN_BAIUM" => {
                if status(ctx) == DEAD {
                    grand_boss::set_respawn_time(ctx.world, BAIUM, ctx.world.now_millis());
                    ctx.cancel_timer("CLEAR_STATUS", 0, 0);
                    ctx.cancel_quest_timers("CLEAR_ZONE");
                    clear_status(ctx);
                } else if player != 0 {
                    admin_message(
                        ctx,
                        player,
                        "Baium: You cannot respawn Baium while Baium is alive!",
                    );
                }
            }
            "ABORT_FIGHT" => {
                if status(ctx) == IN_FIGHT {
                    ctx.world.baium.baium = None;
                    clear_zone(ctx);
                    clear_status(ctx);
                    if player != 0 {
                        admin_message(ctx, player, "Baium: Aborting fight!");
                    }
                } else if player != 0 {
                    admin_message(ctx, player, "Baium: You cannot abort attack right now!");
                }
                ctx.cancel_quest_timers("CHECK_ATTACK");
                ctx.cancel_quest_timers("SELECT_TARGET");
            }
            "DESPAWN_MINIONS" => {
                if status(ctx) == IN_FIGHT {
                    for angel in ctx.world.npcs_with_id(ARCHANGEL).to_vec() {
                        if in_zone(ctx, angel) {
                            ctx.delete_npc_of(angel);
                        }
                    }
                    if player != 0 {
                        admin_message(ctx, player, "Baium: All archangels has been deleted!");
                    }
                } else if player != 0 {
                    admin_message(
                        ctx,
                        player,
                        "Baium: You cannot despawn archangels right now!",
                    );
                }
            }
            "MANAGE_SKILLS" if npc != 0 => manage_skills(ctx, npc),
            _ => {}
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        ctx.world.baium.last_attack_time = ctx.world.now_millis();
        let npc = ctx.npc;
        let attacker = ctx.player;
        if attacker == 0 {
            return;
        }
        let damage = ctx.world.quest_attack_damage;
        if ctx.npc_id == BAIUM {
            crate::game_loop::npc::bosses::combat::anti_strider(ctx.world, npc, attacker);
            let melee = ctx.attack_skill_id().is_none();
            boss_threat::on_boss_damage(ctx.world, npc, attacker, damage, melee);
            manage_skills(ctx, npc);
        } else if ctx.npc_id == ARCHANGEL {
            if ctx.world.roll(100) < 10 {
                let hated = most_hated(ctx, npc);
                let near = hated.filter(|&h| {
                    dist3d(ctx, npc, h).is_some_and(|d| d < 1000.0) && in_zone(ctx, h)
                });
                if let Some(h) = near {
                    ctx.npc_cast(npc, h, SPEAR_ATTACK, 1);
                } else if in_zone(ctx, attacker) {
                    ctx.npc_cast(npc, attacker, SPEAR_ATTACK, 1);
                }
            }
            let low = crate::game_loop::helpers::hp_pair(ctx.world, npc)
                .is_some_and(|(cur, max)| cur / max < 0.5);
            if ctx.world.roll(100) < 5 && low {
                ctx.npc_cast(npc, npc, ANGEL_HEAL, 1);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if !in_zone(ctx, ctx.player) {
            return;
        }
        set_status(ctx, DEAD);
        ctx.add_spawn(
            TELEPORT_CUBE,
            TELEPORT_CUBE_LOC,
            false,
            TELEPORT_CUBE_LIFETIME_MS,
            0,
        );
        zone_broadcast(ctx, &crate::network::server_packets::play_sound("BS01_D"));
        let window = ctx.world.cfg.grand_boss.baium;
        let delay = grand_boss::respawn_delay_ms(ctx.world, window);
        let at = ctx.world.now_millis() + delay;
        tracing::info!("Baium will respawn at: {at}");
        grand_boss::set_respawn_time(ctx.world, BAIUM, at);
        ctx.start_quest_timer_for("CLEAR_STATUS", delay.max(0) as u64, 0, 0, false);
        ctx.start_quest_timer_for("CLEAR_ZONE", TELEPORT_CUBE_LIFETIME_MS, 0, 0, false);
        ctx.cancel_timer("CHECK_ATTACK", npc, 0);
        ctx.cancel_quest_timers("SELECT_TARGET");
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let npc = ctx.npc;
        if !in_zone(ctx, creature)
            || crate::game_loop::npc::npc_id_of(ctx.world, creature) == Some(BAIUM_STONE)
        {
            return;
        }
        let ratio = crate::game_loop::helpers::hp_pair(ctx.world, npc)
            .map_or(1.0, |(cur, max)| if max > 0.0 { cur / max } else { 1.0 });
        let cleric = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&creature)
            .is_some_and(|p| {
                ctx.world
                    .data
                    .categories
                    .contains("CLERIC_GROUP", p.class_id)
            });
        if cleric {
            if ratio < 0.25 {
                refresh_ai_params(ctx, npc, creature, 10_000, 10_000);
            } else if ratio < 0.5 {
                refresh_ai_params(ctx, npc, creature, 10_000, 6000);
            } else if ratio < 0.75 {
                refresh_ai_params(ctx, npc, creature, 10_000, 3000);
            } else {
                refresh_ai_params(ctx, npc, creature, 10_000, 2000);
            }
        } else {
            refresh_ai_params(ctx, npc, creature, 10_000, 1000);
        }
        manage_skills(ctx, npc);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        let npc = ctx.npc;
        if npc != 0 {
            ctx.start_quest_timer_for("MANAGE_SKILLS", 1000, npc, 0, false);
        }
        if npc != 0
            && let Some(baium) = ctx.world.baium.baium.filter(|&b| !is_dead(ctx, b))
            && !in_zone(ctx, npc)
        {
            let (x, y, z, heading) = BAIUM_SPAWN;
            ctx.npc_teleport(baium, (x, y, z));
            ctx.npc_set_heading(baium, heading);
        }
    }
}
