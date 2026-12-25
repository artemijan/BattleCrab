//! Orbis Temple's arena (instances 180 and 181) — port of
//! `dist/game/data/scripts/ai/bosses/Octavis/`: Octavis drawn by his beast,
//! open to blows only while it is below half its HP; on foot, with gladiators
//! from six gates and beasts of the arena; and at last alone. And Lydia, who
//! lets a command channel in.
//!
//! F228: the timers between the stages hung on whoever struck the last blow,
//! and stopped with them if they left; those between the two doors when these
//! closed were shut in; a gladiator whose respawn was pending joined the last
//! stage, and so did those still to come if Octavis fell in the first 24
//! seconds.
//!
//! Not from Java: neither the first Octavis nor his beast did any harm there,
//! their own AI being off. Here each uses the skills of its `<parameters>`
//! every ten seconds, except for the common Octavis, whose one skill (14285)
//! has no effect in the data.

use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::distance::{distance_2d, within_3d};
use crate::game_loop::space::zones;
use crate::scripts::ai::bosses::tauti::tauti_warzone::{Attack, cast_something};

const COMMON: i32 = 180;
const EXTREME: i32 = 181;

const LYDIA: i32 = 32892;
const DOOR_MANAGER: i32 = 18984;
// Common, extreme.
const OCTAVIS_1: [i32; 2] = [29191, 29209];
const OCTAVIS_2: [i32; 2] = [29193, 29211];
const BEASTS: [i32; 2] = [29192, 29210];
const BEASTS_OF_THE_ARENA: [i32; 2] = [22929, 23087];
const GLADIATORS: [i32; 2] = [22928, 23086];
/// The first two.
const ATTACK_NPCS: [i32; 4] = [29191, 29209, 29193, 29211];
/// All three.
const KILL_NPCS: [i32; 6] = [29191, 29209, 29193, 29211, 29194, 29212];

const SWORD_ENERGY: (i32, i32) = (14026, 1);
const RAGE: (i32, i32) = (14027, 1);
const MEDUSAS_SOUL: (i32, i32) = (14575, 1);
const BEAST_ATTACKS: [Attack; 2] = [
    (14023, 0.0, 400.0), // Hero's Teleport
    (14024, 0.0, 450.0), // Ancient Hero's Roar
];
const ARROW_SHAFT: [Attack; 1] = [(14025, 0.0, 150.0)];
const CAST_PERIOD: u64 = 10_000;

const BATTLE: (i32, i32, i32) = (208720, 120576, -10000);
const OCTAVIS_SPAWN: (i32, i32, i32, i32) = (207069, 120580, -9987, 0);
const ARENA: (i32, i32, i32) = (207244, 120579, -10008);
const ARENA_GATES: [(i32, i32, i32, i32); 6] = [
    (206681, 119327, -9987, 0),
    (207724, 119303, -9987, 0),
    (208472, 120047, -9987, 0),
    (208484, 121110, -9987, 0),
    (207730, 121859, -9987, 0),
    (206654, 121865, -9987, 0),
];
/// Far from anyone: the beast leaves its chain there ("pure hack" in Java).
const NOWHERE: (i32, i32, i32) = (-126920, -234182, -15563);
const CORRIDOR: i32 = 12042;
const DOOR_1: i32 = 26210002;
const DOOR_2: i32 = 26210001;

const MOVIE_OPENING: i32 = 35;
const MOVIE_PHASE_A: i32 = 36;
const MOVIE_PHASE_B: i32 = 37;
const MOVIE_ENDING: i32 = 38;
const USM_ENDING: i32 = 6;

/// The door manager's.
const SECOND_DOOR_OPEN: &str = "SECOND_DOOR_OPEN";
const CLOSE_DOORS: &str = "CLOSE_DOORS";
const START_STAGE_1: &str = "START_STAGE_1";
const END_STAGE_1: &str = "END_STAGE_1";
const START_STAGE_2: &str = "START_STAGE_2";
const END_STAGE_2: &str = "END_STAGE_2";
const START_STAGE_3: &str = "START_STAGE_3";
const END_STAGE_3: &str = "END_STAGE_3";
const USM_SCENE: &str = "USM_SCENE_TIMER";
/// The first Octavis's and his beast's.
const FOLLOW_BEASTS: &str = "FOLLOW_BEASTS";
const BEASTS_CHECK_HP: &str = "BEASTS_CHECK_HP";
const CAST: &str = "CAST";
/// The second Octavis's.
const GLADIATOR_START_SPAWN: &str = "GLADIATOR_START_SPAWN";
const ARENA_BEASTS_SPAWN: &str = "BEASTS_MINIONS_SPAWN";
const MINION_CALL: &str = "MINION_CALL";
const ATTACK: &str = "ATTACK_TIMER";
const MEDUSA: &str = "MEDUSA_SKILL_TIMER";
/// A gladiator's.
const GLADIATOR_ENTERS: &str = "GLADIATOR_ENTERS";
const GLADIATOR_MOVING: &str = "GLADIATOR_MOVING";

const OPENED: &str = "opened";
const GATE: &str = "SPAWN_INDEX";
const STARTED: &str = "STARTED";
const HP_STATE: &str = "HP_STATE";

// The instance's status.
const DOORS_CLOSED: i32 = 1;
const SECOND_STAGE: i32 = 2;
const LAST_STAGE: i32 = 3;

pub struct OctavisWarzone;

/// 0 in the common arena, 1 in the extreme one.
fn mode(ctx: &QuestCtx, world: i32) -> Option<usize> {
    match ctx.instance_template(world) {
        COMMON => Some(0),
        EXTREME => Some(1),
        _ => None,
    }
}

fn gladiators(mode: usize, gate: i32) -> String {
    format!("magmeld4_2621_g{}{gate}m1", ["mo", "ro"][mode])
}

impl QuestScript for OctavisWarzone {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "OctavisWarzone"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Octavis"
    }
    fn instance_templates(&self) -> &[i32] {
        &[COMMON, EXTREME]
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &GLADIATORS
    }
    fn move_finished_npcs(&self) -> &[i32] {
        &GLADIATORS
    }
    fn attack_npcs(&self) -> &[i32] {
        &ATTACK_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &OCTAVIS_2
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[DOOR_MANAGER]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[CORRIDOR]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != LYDIA {
            return None;
        }
        let (template, page) = match event {
            "enterEasyInstance" => (COMMON, "PartyEnterCommon.html"),
            "enterExtremeInstance" => (EXTREME, "PartyEnterExtreme.html"),
            "reenterInstance" => {
                let template = active_arena(ctx)?;
                ctx.enter_instance(template)?;
                return Some("PartyMemberReenter.html".to_string());
            }
            _ => return None,
        };
        let world = ctx.enter_instance(template)?;
        if ctx.instance_param(world, OPENED) != 0 {
            return None;
        }
        ctx.set_instance_param(world, OPENED, 1);
        Some(page.to_string())
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.player == 0 || mode(ctx, world).is_none() || ctx.npc_script_value() != 0 {
            return;
        }
        ctx.set_npc_script_value(1);
        ctx.open_close_instance_door(world, DOOR_1, true);
        ctx.add_timer(SECOND_DOOR_OPEN, 3000, npc, 0);
        ctx.add_timer(CLOSE_DOORS, 60_000, npc, 0);
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        let world = instance_of(ctx.world, creature);
        if ctx.player != 0
            && mode(ctx, world).is_some()
            && ctx.instance_status(world) >= DOORS_CLOSED
        {
            let (x, y, z) = BATTLE;
            teleport_player(ctx.world, creature, x, y, z);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world = ctx.npc_instance();
        let Some(mode) = mode(ctx, world) else {
            return;
        };
        match ctx.npc_id {
            DOOR_MANAGER => stage_timer(ctx, world, mode, event),
            id if id == GLADIATORS[mode] => gladiator_timer(ctx, world, event),
            _ if ctx.is_oid_dead(ctx.npc) => {}
            id if id == OCTAVIS_2[mode] => second_octavis_timer(ctx, world, mode, event),
            _ => beast_timer(ctx, world, mode, event),
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let Some(mode) = mode(ctx, ctx.npc_instance()) else {
            return;
        };
        let (npc, ratio) = (ctx.npc, ctx.npc_hp_ratio());
        if ctx.npc_id == OCTAVIS_1[mode] {
            let effect = [0.9, 0.8, 0.7, 0.6, 0.5]
                .iter()
                .filter(|&&step| ratio < step)
                .count();
            ctx.npc_set_display_effect(npc, effect as i32);
            return;
        }
        if ctx.npc_var_int(STARTED) == 0 {
            ctx.set_npc_var_int(STARTED, 1);
            ctx.add_timer(GLADIATOR_START_SPAWN, 6000, npc, 0);
            ctx.add_timer(ATTACK, 15_000, npc, 0);
            ctx.add_timer(MINION_CALL, 30_000, npc, 0);
            ctx.add_timer(ARENA_BEASTS_SPAWN, 1000, npc, 0);
        }
        let state = ctx.npc_var_int(HP_STATE);
        if 1.0 - ratio > 0.01 * f64::from(state) {
            if state % 5 == 0 {
                ctx.npc_set_display_effect(npc, 5);
                ctx.add_timer(MEDUSA, 15_000, npc, 0);
            } else {
                ctx.npc_set_display_effect(npc, state % 5);
            }
            ctx.set_npc_var_int(HP_STATE, state + 1);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == MEDUSAS_SOUL.0 {
            ctx.npc_set_display_effect(ctx.npc, 6);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        let (Some(mode), Some(manager)) = (mode(ctx, world), ctx.instance_npc(world, DOOR_MANAGER))
        else {
            return;
        };
        if ctx.npc_id == OCTAVIS_1[mode] {
            ctx.cancel_timer(FOLLOW_BEASTS, ctx.npc, 0);
            ctx.cancel_timer(CAST, ctx.npc, 0);
            for beast in ctx.instance_alive_npcs(world, BEASTS[mode]) {
                ctx.cancel_timer(BEASTS_CHECK_HP, beast, 0);
                ctx.cancel_timer(CAST, beast, 0);
                ctx.npc_cancel_route(beast);
                ctx.npc_teleport(beast, NOWHERE);
                ctx.delete_npc_of(beast);
            }
            ctx.add_timer(END_STAGE_1, 1000, manager, 0);
        } else if ctx.npc_id == OCTAVIS_2[mode] {
            ctx.set_instance_status(world, LAST_STAGE);
            for beast in ctx.instance_alive_npcs(world, BEASTS_OF_THE_ARENA[mode]) {
                ctx.npc_do_die(beast, 0);
            }
            for gate in 1..=6 {
                ctx.despawn_instance_group(world, &gladiators(mode, gate));
            }
            ctx.add_timer(END_STAGE_2, 3000, manager, 0);
        } else {
            ctx.add_timer(END_STAGE_3, 2000, manager, 0);
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        }
    }

    /// The gladiator's world and its spawn line are known only a moment later.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_stay_put(ctx.npc);
        ctx.add_timer(GLADIATOR_ENTERS, 100, ctx.npc, 0);
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if mode(ctx, world).is_some() {
            let gate = ctx.npc_param_int(ctx.npc, "My_DoorName", -1);
            ctx.open_close_instance_door(world, gate, false);
        }
    }
}

/// The arena that lets the player in, by its template.
fn active_arena(ctx: &QuestCtx) -> Option<i32> {
    let world = ctx.world.instances.allowed_instance_of(ctx.player)?;
    mode(ctx, world)?;
    Some(ctx.instance_template(world))
}

fn stage_timer(ctx: &mut QuestCtx, world: i32, mode: usize, event: &str) {
    let manager = ctx.npc;
    match event {
        SECOND_DOOR_OPEN => ctx.open_close_instance_door(world, DOOR_2, true),
        CLOSE_DOORS => {
            ctx.open_close_instance_door(world, DOOR_2, false);
            ctx.open_close_instance_door(world, DOOR_1, false);
            ctx.set_instance_status(world, DOORS_CLOSED);
            ctx.npc_teleport(manager, BATTLE);
            let (x, y, z) = BATTLE;
            for player in zones::players_in_zone(ctx.world, CORRIDOR) {
                if instance_of(ctx.world, player) == world {
                    teleport_player(ctx.world, player, x, y, z);
                }
            }
            ctx.play_movie_in_instance(world, MOVIE_OPENING);
            ctx.add_timer(START_STAGE_1, 26_500, manager, 0);
        }
        START_STAGE_1 => {
            for beast in ctx.spawn_instance_group(world, "STAGE_1") {
                ctx.npc_disable_core_ai(beast);
                ctx.npc_set_undying(beast, true);
                ctx.npc_stay_put(beast);
                ctx.npc_set_running(beast);
                ctx.add_repeating_timer(BEASTS_CHECK_HP, 5000, beast, 0);
                ctx.add_repeating_timer(CAST, CAST_PERIOD, beast, 0);
                ctx.npc_start_route(beast, "octabis_superpoint");
                let Some(octavis) = ctx.add_spawn(OCTAVIS_1[mode], OCTAVIS_SPAWN, false, 0, world)
                else {
                    continue;
                };
                ctx.npc_disable_core_ai(octavis);
                ctx.npc_set_running(octavis);
                ctx.npc_send_channeling_effect(octavis, beast, 1);
                ctx.npc_set_targetable(octavis, false);
                ctx.npc_stay_put(octavis);
                ctx.add_repeating_timer(FOLLOW_BEASTS, 500, octavis, 0);
                if mode == 1 {
                    ctx.add_repeating_timer(CAST, CAST_PERIOD, octavis, 0);
                }
            }
        }
        END_STAGE_1 => {
            ctx.play_movie_in_instance(world, MOVIE_PHASE_A);
            ctx.add_timer(START_STAGE_2, 12_000, manager, 0);
        }
        END_STAGE_2 => {
            ctx.play_movie_in_instance(world, MOVIE_PHASE_B);
            ctx.add_timer(START_STAGE_3, 15_000, manager, 0);
        }
        START_STAGE_2 | START_STAGE_3 => {
            let group = if event == START_STAGE_2 {
                ctx.set_instance_status(world, SECOND_STAGE);
                "STAGE_2"
            } else {
                "STAGE_3"
            };
            for octavis in ctx.spawn_instance_group(world, group) {
                ctx.npc_stay_put(octavis);
            }
        }
        END_STAGE_3 => {
            ctx.play_movie_in_instance(world, MOVIE_ENDING);
            ctx.add_timer(USM_SCENE, 40_000, manager, 0);
        }
        USM_SCENE => ctx.instance_show_usm(world, USM_ENDING),
        _ => {}
    }
}

/// The beast's timers, and those of the Octavis it draws.
fn beast_timer(ctx: &mut QuestCtx, world: i32, mode: usize, event: &str) {
    let npc = ctx.npc;
    match event {
        FOLLOW_BEASTS => {
            for beast in ctx.instance_alive_npcs(world, BEASTS[mode]) {
                if let Some((x, y, z, _)) = ctx.npc_location(beast) {
                    ctx.npc_move_to(npc, (x, y, z));
                    ctx.npc_send_channeling_effect(npc, beast, 1);
                }
            }
        }
        BEASTS_CHECK_HP => {
            let ratio = ctx.npc_hp_ratio();
            if ratio < 0.5 {
                ctx.set_npc_script_value(1);
            } else if ratio > 0.9 {
                ctx.set_npc_script_value(0);
            }
            if ctx.npc_script_value() == 1 {
                // `addFixedValue(REGENERATE_HP_RATE, 100)`, per three seconds.
                let healed = 100.0 * 5.0 / 3.0;
                ctx.restore_hp_fraction(npc, healed / ctx.npc_max_hp(npc).max(1.0));
            }
            for octavis in ctx.instance_alive_npcs(world, OCTAVIS_1[mode]) {
                ctx.npc_set_targetable(octavis, ratio < 0.5);
            }
        }
        CAST if ctx.npc_id == BEASTS[mode] => cast_something(ctx, &BEAST_ATTACKS),
        CAST => cast_something(ctx, &ARROW_SHAFT),
        _ => {}
    }
}

fn second_octavis_timer(ctx: &mut QuestCtx, world: i32, mode: usize, event: &str) {
    let npc = ctx.npc;
    match event {
        GLADIATOR_START_SPAWN => {
            let gate = ctx.npc_var_int(GATE) + 1;
            if gate <= 6 {
                ctx.set_npc_var_int(GATE, gate);
                ctx.spawn_instance_group(world, &gladiators(mode, gate));
                ctx.add_timer(GLADIATOR_START_SPAWN, 3000, npc, 0);
            }
        }
        ARENA_BEASTS_SPAWN => {
            let mut spawned = 0;
            // The end is rolled anew each time, as in Java.
            while spawned < ctx.roll(10) {
                spawned += 1;
                let gate = ARENA_GATES[ctx.roll(6) as usize];
                let id = BEASTS_OF_THE_ARENA[mode];
                let Some(beast) = ctx.add_spawn(id, gate, false, 0, world) else {
                    continue;
                };
                ctx.npc_set_running(beast);
                ctx.npc_stay_put(beast);
                let (x, y, z) = ARENA;
                let spot = (x - 500 + ctx.roll(1001), y - 500 + ctx.roll(1001), z);
                ctx.npc_move_to(beast, spot);
            }
            let wait = 30_000 + ctx.roll(10) as u64 * 1000;
            ctx.add_timer(ARENA_BEASTS_SPAWN, wait, npc, 0);
        }
        MINION_CALL => {
            let hated = ctx.npc_most_hated(npc);
            if let Some(player) = hated.filter(|&h| {
                ctx.world.objects.has_component::<data::model::Player>(&h)
                    && within_3d(ctx.world, npc, h, 5000.0)
            }) {
                for id in [BEASTS_OF_THE_ARENA[mode], GLADIATORS[mode]] {
                    for minion in ctx.instance_alive_npcs(world, id) {
                        if within_3d(ctx.world, npc, minion, 4000.0) {
                            ctx.npc_attack_player_desire(minion, player);
                        }
                    }
                }
            }
            let wait = 5000 + ctx.roll(5) as u64 * 1000;
            ctx.add_timer(MINION_CALL, wait, npc, 0);
        }
        ATTACK => {
            if let Some(target) = ctx
                .npc_most_hated(npc)
                // Java `calculateDistance2D(mostHated) < 1000`.
                .filter(|&h| distance_2d(ctx.world, npc, h).is_some_and(|d| d < 1000.0))
            {
                let skill = if ctx.roll(5) < 3 { SWORD_ENERGY } else { RAGE };
                ctx.npc_do_cast(npc, target, skill);
            }
            let wait = (7 + ctx.roll(3)) as u64 * 1000;
            ctx.add_timer(ATTACK, wait, npc, 0);
        }
        MEDUSA => {
            ctx.npc_do_cast(npc, npc, MEDUSAS_SOUL);
        }
        _ => {}
    }
}

fn gladiator_timer(ctx: &mut QuestCtx, world: i32, event: &str) {
    let npc = ctx.npc;
    match event {
        GLADIATOR_ENTERS if ctx.instance_status(world) != SECOND_STAGE => ctx.delete_npc(),
        GLADIATOR_ENTERS => {
            let gate = ctx.npc_param_int(npc, "My_DoorName", -1);
            ctx.open_close_instance_door(world, gate, true);
            ctx.add_timer(GLADIATOR_MOVING, 3000, npc, 0);
        }
        GLADIATOR_MOVING if !ctx.is_oid_dead(npc) => {
            let [x, y] = ["Move_to_X", "Move_to_Y"].map(|p| ctx.npc_param_int(npc, p, 0));
            if x != 0 && y != 0 {
                ctx.npc_set_running(npc);
                ctx.npc_move_to(npc, (x, y, -10008));
            }
        }
        _ => {}
    }
}

/// Lydia's own pages.
pub struct Lydia;

impl QuestScript for Lydia {
    fn id(&self) -> i32 {
        // An NPC's pages, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Lydia"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Octavis/Lydia"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if active_arena(ctx).is_some() {
            "Lydia-02.html"
        } else {
            "Lydia-01.html"
        };
        Some(page.to_string())
    }

    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        ["Lydia-03.html", "Lydia-04.html", "Lydia-05.html"]
            .contains(&event)
            .then(|| event.to_string())
    }
}
