//! Teredor's dwelling (instance 160) — port of
//! `dist/game/data/scripts/ai/bosses/Teredor/`: Filaur of Schuttgart lets a
//! party of five to seven in. Beetles hatch the eggs on the way, a Teredor who
//! is not the real one runs past, and the real one walks off in a cloud of
//! poison four times as he weakens.
//!
//! F230: a blow that took Teredor past a whole stage ended these walks for
//! good; every blow of a beetle hatched the eggs around it, not only its
//! incubation; and a dead egg could still hatch.
//!
//! Java names his shields (14114, 14115), his rage (14116) and more orders to
//! the eggs in comments alone, and so does the port.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::distance::within_3d;
use commons::number::ToNumber;

const TEMPLATE: i32 = 160;
const MIN_PLAYERS: usize = 5;

const FILAUR: i32 = 30535;
const TEREDOR: i32 = 25785;
const FAKE_TEREDOR: i32 = 25801;
const POISON_CLOUD: i32 = 18998;
const POS_CHECKER: i32 = 18999;
const EGG: i32 = 18997;
const BEETLE: i32 = 19024;
const HATCHED_MILLIPEDE: i32 = 18993;
const HATCHED_UNDERBUG: i32 = 18994;
const AWAKENED_MILLIPEDE: i32 = 18995;
const MUTATED_MILLIPEDE: i32 = 19000;
const ELITE_MILLIPEDE: i32 = 19015;
const TEREDORS_LARVA: i32 = 19016;

const FAKE_TEREDOR_WEAPON: i32 = 15280;

const JUMP: (i32, i32) = (6268, 1);
const CLOUD_POISON: (i32, i32) = (14113, 1);
const INCUBATION: (i32, i32) = (14412, 1);
const TEREDOR_POISON: i32 = 14112;

/// 1811220.
const TEREDOR_SUMMONS_SUBORDINATE: i32 = 1_811_220;
const TOP_CENTER: i32 = 2;

/// Teredor walks off when his HP, in whole percent as Java's
/// `getCurrentHpPercent` truncates it, falls to each of these. Java's bands
/// are `80..60`, `60..40`, `40..20` and `< 20`, tried in that order, so 60, 40
/// and 20 still belong to the band above.
const STAGES: [i32; 4] = [80, 59, 39, 19];
/// And the chance, from each on, that a blow is answered with poison.
const POISON_CHANCE: [i32; 4] = [1, 3, 5, 5];
/// How many clouds he leaves on each walk.
const CLOUDS: i32 = 6;

const ENTER: &str = "ENTER";
const CAST_OWN: &str = "CAST_OWN";
const LAIR_CHECK: &str = "TEREDOR_LAIR_CHECK";
const RUN_OVER: &str = "TEREDOR_RUNTIMER";
const TEREDOR_CLOUD: &str = "TEREDOR_POISON_TIMER";
const FAKE_CLOUD: &str = "FAKE_TEREDOR_POISON_TIMER";
const FAKE_REUSE: &str = "FAKE_TEREDOR_ELITE_REUSE";
const POISON: &str = "POISON_TIMER";
const EGG_WAKES: &str = "EGG_SPAWN_TIMER";
const EGGS_HATCH: &str = "EGG_SPAWN_TIMER_2";

const STATUS: &str = "TEREDOR_STATUS";
const CLOUDS_LEFT: &str = "CLOUDS_LEFT";
/// Whom the egg, or the checker by the eggs, saw.
const SEEN: &str = "SEE_CREATURE_ID";

pub struct TeredorWarzone;

/// The routes of what wakes by itself in an egg, by its spot.
fn routes(spot: i32) -> std::ops::RangeInclusive<i32> {
    match spot {
        1 => 101..=105,
        2 => 106..=110,
        3 => 111..=113,
        4 => 114..=115,
        5 => 116..=117,
        6 => 118..=120,
        _ => 121..=122,
    }
}

fn one_of(ctx: &QuestCtx, kinds: &[i32]) -> i32 {
    *ctx.pick(kinds)
}

/// `npc_id` where `npc` is, and at `foe`'s throat if there is one.
fn spawn_at(ctx: &mut QuestCtx, npc: i32, npc_id: i32, foe: i32) -> Option<i32> {
    let world = ctx.npc_instance();
    let (x, y, z, _) = ctx.npc_location(npc)?;
    let spawned = ctx.add_spawn(npc_id, (x, y, z, 0), false, 0, world)?;
    let met = foe != 0
        && crate::game_loop::helpers::instance_of(ctx.world, foe) == world
        && within_3d(ctx.world, spawned, foe, 2000.0);
    if met {
        ctx.npc_attack_player_desire(spawned, foe);
    }
    Some(spawned)
}

fn eggs_around(ctx: &QuestCtx, range: f64) -> Vec<i32> {
    let npc = ctx.npc;
    ctx.instance_alive_npcs(ctx.npc_instance(), EGG)
        .into_iter()
        .filter(|&egg| within_3d(ctx.world, npc, egg, range))
        .collect()
}

/// It stops, and casts on itself as soon as it can.
fn cast_own(ctx: &mut QuestCtx, skill: (i32, i32)) {
    let npc = ctx.npc;
    ctx.npc_stop_move(npc);
    if !ctx.npc_do_cast(npc, npc, skill) {
        ctx.add_timer(CAST_OWN, 500, npc, 0);
    }
}

/// Teredor's poison on whoever struck him, and a cloud of it under them.
fn poison(ctx: &mut QuestCtx, level: i32) {
    let (npc, foe) = (ctx.npc, ctx.player);
    ctx.npc_stop_move(npc);
    ctx.npc_do_cast(npc, foe, (TEREDOR_POISON, level));
    spawn_at(ctx, foe, POISON_CLOUD, 0);
}

/// He leaves the fight for half a minute and goes on along his route.
fn walk_off(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    ctx.npc_disable_core_ai(npc);
    ctx.npc_set_targetable(npc, false);
    ctx.npc_abort_attack(npc);
    ctx.npc_abort_cast(npc);
    ctx.npc_clear_aggro(npc);
    ctx.npc_set_active(npc);
    ctx.npc_social_action(npc, 4);
    ctx.set_npc_var_int(CLOUDS_LEFT, CLOUDS);
    ctx.add_timer(TEREDOR_CLOUD, 2000, npc, 0);
    ctx.add_timer(RUN_OVER, 30_000, npc, 0);
}

impl QuestScript for TeredorWarzone {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "TeredorWarzone"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Teredor"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[FILAUR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FILAUR]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[BEETLE, FAKE_TEREDOR, TEREDOR, POISON_CLOUD]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[BEETLE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[TEREDOR]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[EGG, TEREDOR]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[BEETLE, POS_CHECKER, EGG, FAKE_TEREDOR]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != FILAUR {
            return None;
        }
        let page = match event {
            "enterInstance" => {
                ctx.enter_instance(TEMPLATE);
                return None;
            }
            "checkConditions" => {
                let inside = ctx.world.instances.allowed_instance_of(ctx.player);
                if inside.is_some_and(|id| ctx.instance_template(id) == TEMPLATE) {
                    ctx.enter_instance(TEMPLATE);
                    return None;
                }
                let party = ctx.party_members();
                if party.is_empty() {
                    "condNoParty.html"
                } else if party[0] != ctx.player {
                    "condNoPartyLeader.html"
                } else if party.len() < MIN_PLAYERS {
                    "condMinLimit.html"
                } else {
                    "30535-01.html"
                }
            }
            "30535-02.html" => event,
            _ => return None,
        };
        Some(page.to_string())
    }

    /// The world and the spawn line are known only a moment later.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_timer(ENTER, 100, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE || ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            ENTER => enter(ctx),
            CAST_OWN => {
                let skill = if ctx.npc_id == BEETLE {
                    INCUBATION
                } else {
                    JUMP
                };
                cast_own(ctx, skill);
            }
            POISON => {
                ctx.npc_do_cast(npc, npc, CLOUD_POISON);
            }
            FAKE_CLOUD => {
                spawn_at(ctx, npc, POISON_CLOUD, 0);
            }
            FAKE_REUSE => ctx.set_npc_script_value(0),
            EGG_WAKES => {
                let mut routes = routes(ctx.npc_param_int(npc, "Spot", 0));
                let nth = ctx.world.roll_index(routes.clone().count());
                let awakened = spawn_at(ctx, npc, AWAKENED_MILLIPEDE, 0);
                if let (Some(awakened), Some(route)) = (awakened, routes.nth(nth)) {
                    ctx.npc_start_route(awakened, &format!("trajan{route}"));
                }
                ctx.delete_npc();
            }
            EGGS_HATCH => {
                let foe = ctx.npc_var_int(SEEN);
                for egg in eggs_around(ctx, 800.0) {
                    let kinds: &[i32] = match ctx.npc_param_int(egg, "Spot", 0) {
                        1 => &[TEREDORS_LARVA, MUTATED_MILLIPEDE],
                        7 => &[MUTATED_MILLIPEDE, HATCHED_UNDERBUG, HATCHED_MILLIPEDE],
                        _ => &[MUTATED_MILLIPEDE, HATCHED_UNDERBUG],
                    };
                    let kind = one_of(ctx, kinds);
                    spawn_at(ctx, egg, kind, foe);
                    ctx.delete_npc_of(egg);
                }
            }
            LAIR_CHECK => {
                let spawned = ctx
                    .world
                    .objects
                    .get_component::<data::model::npc::Npc>(&npc)
                    .map_or(0, |n| n.spawn_loc.0);
                let away = ctx.npc_location(npc).map_or(0, |p| spawned - p.0);
                if !(-2000..=1000).contains(&away) {
                    ctx.instance_screen_message_npc_string(
                        world,
                        TEREDOR_SUMMONS_SUBORDINATE,
                        TOP_CENTER,
                        4000,
                        false,
                        &[],
                    );
                    spawn_at(ctx, npc, ELITE_MILLIPEDE, 0);
                }
            }
            TEREDOR_CLOUD => {
                let left = ctx.npc_var_int(CLOUDS_LEFT);
                if left > 0 {
                    ctx.set_npc_var_int(CLOUDS_LEFT, left - 1);
                    spawn_at(ctx, npc, POISON_CLOUD, 0);
                    ctx.add_timer(TEREDOR_CLOUD, 2000, npc, 0);
                }
            }
            RUN_OVER => {
                ctx.npc_enable_core_ai(npc);
                ctx.npc_set_targetable(npc, true);
                ctx.npc_social_action(npc, 3);
            }
            _ => {}
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        let player = ctx
            .world
            .objects
            .has_component::<data::model::Player>(&creature);
        if ctx.instance_template(world) != TEMPLATE || !player || ctx.npc_script_value() != 0 {
            return;
        }
        ctx.set_npc_script_value(1);
        match ctx.npc_id {
            BEETLE => cast_own(ctx, INCUBATION),
            FAKE_TEREDOR => {
                cast_own(ctx, JUMP);
                ctx.add_timer(FAKE_REUSE, 30_000, npc, 0);
                spawn_at(ctx, npc, ELITE_MILLIPEDE, creature);
            }
            POS_CHECKER => {
                let (group, eggs) = match ctx.npc_param_int(npc, "Spot", 0) {
                    1 => ("schuttgart29_2512_sp1m1", true),
                    3 => ("schuttgart29_2512_sp2m1", true),
                    5 => ("schuttgart29_2512_sp4m1", false),
                    6 => ("schuttgart29_2512_306m1", true),
                    7 => ("schuttgart29_2512_305m1", true),
                    _ => return,
                };
                ctx.spawn_instance_group(world, group);
                if eggs {
                    for egg in eggs_around(ctx, 800.0) {
                        ctx.npc_set_display_effect(egg, 2);
                    }
                    ctx.set_npc_var_int(SEEN, creature);
                    ctx.add_timer(EGGS_HATCH, 30_000, npc, 0);
                }
            }
            EGG => {
                ctx.set_npc_var_int(SEEN, creature);
                let wait = (180 + ctx.roll(120)).to_u64() * 1000;
                ctx.add_timer(EGG_WAKES, wait, npc, 0);
            }
            _ => {}
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE || skill_id != INCUBATION.0 {
            return;
        }
        for egg in eggs_around(ctx, 500.0) {
            ctx.npc_set_display_effect(egg, 2);
            let seen = ctx.npc_var_int_of(egg, SEEN);
            if seen != 0 && ctx.instance_players(world).contains(&seen) {
                let kind = one_of(ctx, &[HATCHED_MILLIPEDE, HATCHED_UNDERBUG]);
                spawn_at(ctx, egg, kind, seen);
                ctx.delete_npc_of(egg);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE || ctx.npc_core_ai_disabled(npc) {
            return;
        }
        let percent = (ctx.npc_hp_ratio() * 100.0).to_i32();
        let stage = STAGES.iter().filter(|&&s| percent <= s).count();
        // Java rolls for the far poison on every blow, before the stages and
        // apart from them (round 18: the port rolled it only in place of the
        // stage's own roll, and not on the blow that sent him off).
        if !within_3d(ctx.world, npc, ctx.player, 450.0) && ctx.roll(100) < 5 {
            poison(ctx, 1);
        }
        if stage.to_i32() > ctx.npc_var_int(STATUS) {
            ctx.set_npc_var_int(STATUS, stage.to_i32());
            match stage {
                3 => ctx.npc_set_display_effect(npc, 4),
                4 => ctx.npc_set_display_effect(npc, 1),
                _ => {}
            }
            walk_off(ctx);
            return;
        }
        if stage > 0 && ctx.roll(100) < POISON_CHANCE[stage - 1] {
            poison(ctx, if stage == 4 { 2 } else { 1 });
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if ctx.npc_id == TEREDOR {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        } else if ctx.roll(4) < 3 {
            let kind = one_of(ctx, &[MUTATED_MILLIPEDE, TEREDORS_LARVA]);
            let killer = ctx.player;
            spawn_at(ctx, npc, kind, killer);
            ctx.schedule_despawn(npc, 100);
        }
    }
}

/// What each does once it is there.
fn enter(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    match ctx.npc_id {
        TEREDOR => {
            ctx.npc_stay_put(npc);
            ctx.npc_start_route(npc, "trajan5");
            ctx.add_repeating_timer(LAIR_CHECK, 5000, npc, 0);
        }
        BEETLE => {
            if ctx.npc_param_int(npc, "Sp", 0) == 1
                && let Some(route) = ctx.npc_param(npc, "SuperPointName1")
            {
                ctx.npc_start_route(npc, &route);
            }
        }
        FAKE_TEREDOR => {
            if let Some(route) = ctx.npc_param(npc, "SuperPointName") {
                ctx.npc_start_route(npc, &route);
            }
            ctx.npc_set_rhand(npc, FAKE_TEREDOR_WEAPON);
            ctx.add_timer(FAKE_CLOUD, 3000, npc, 0);
        }
        POISON_CLOUD => {
            for seconds in [5, 10, 15, 20] {
                ctx.add_timer(POISON, seconds * 1000, npc, 0);
            }
            ctx.schedule_despawn(npc, 22_000);
        }
        _ => {}
    }
}
