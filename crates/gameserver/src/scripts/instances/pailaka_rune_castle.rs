//! Pailaka under the castles (instances 80–88) and the fortresses (89–109) —
//! port of `dist/game/data/scripts/instances/PailakaRuneCastle/`: the clan
//! that holds the place, in a party of two to seven, frees four seduced
//! victims from three waves of monsters, once a day for each place; it is the
//! second step of quests 727 (castles) and 726 (independent fortresses).
//!
//! F245: the waves hung on whoever had led the party in, and stopped when that
//! player left or went offline. A wave that came before the last was beaten
//! counted as one won, so the third could be skipped or paid for unfought. The
//! castle's day was forgotten with every restart.

use std::sync::LazyLock;

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use crate::game_loop::upkeep::global_vars;
use crate::scripts::instances::fortress_dungeon;

const TEMPLATES: [i32; 30] = [
    80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102,
    103, 104, 105, 106, 107, 108, 109,
];
const FIRST_FORT_TEMPLATE: i32 = 89;
/// Gludio's first, in castle order.
const WARDENS: [i32; 9] = [
    36403, 36404, 36405, 36406, 36407, 36408, 36409, 36410, 36411,
];
/// The first four lie under the castles, the others under the fortresses.
const VICTIMS: [i32; 8] = [36562, 36563, 36564, 36565, 36566, 36567, 36568, 36569];
const CASTLE_QUEST: &str = "Q00727_HopeWithinTheDarkness";
const FORT_QUEST: &str = "Q00726_LightWithinTheDarkness";
static ALL_WARDENS: LazyLock<Vec<i32>> =
    LazyLock::new(|| [&WARDENS[..], &fortress_dungeon::WARDENS[..]].concat());

/// Each wave's group and its banner.
const WAVES: [(&str, i32); 3] = [
    ("monsters_first_wave", 8_888_017),
    ("monsters_second_wave", 8_888_018),
    ("monsters_third_wave", 8_888_019),
];
const TOP_CENTER: i32 = 2;

// The instance's timers; its id follows the name.
const NEXT_WAVE: &str = "SPAWN_NEXT_WAVE";
const DEFEATED_CHECK: &str = "WAVE_DEFEATED_CHECK";
const FORCE_NEXT: &str = "FORCE_NEXT_WAVE";

const DAY_MS: i64 = 24 * 3_600_000;
/// `Instance.finishInstance()`: the configured time to leave.
const FINISH_MIN: i32 = 5;

pub struct PailakaRuneCastle;

fn open_again_var(template: i32) -> String {
    format!("PailakaRuneCastle_{template}")
}

fn arm(ctx: &mut QuestCtx, timer: &str, ms: u64, world: i32) {
    ctx.add_timer(&format!("{timer} {world}"), ms, 0, 0);
}

fn disarm(ctx: &mut QuestCtx, timer: &str, world: i32) {
    ctx.cancel_timer(&format!("{timer} {world}"), 0, 0);
}

/// The instance's status is the number of waves that are over.
fn spawn_wave(ctx: &mut QuestCtx, world: i32) {
    let wave = ctx.instance_status(world) as usize;
    let Some(&(group, banner)) = WAVES.get(wave) else {
        return;
    };
    ctx.instance_screen_message_npc_string(world, banner, TOP_CENTER, 5000, true, &[]);
    let victims: Vec<i32> = VICTIMS
        .iter()
        .flat_map(|&id| ctx.instance_alive_npcs(world, id))
        .collect();
    for monster in ctx.spawn_instance_group(world, group) {
        if victims.is_empty() {
            continue;
        }
        let victim = victims[ctx.roll(victims.len() as i32) as usize];
        // Java's 1-HP blows each way (its own "TODO: find a better way for
        // attack"), which seed both hate lists through the damage path.
        ctx.npc_reduce_current_hp(victim, 1.0, monster);
        ctx.npc_attack_desire(victim, monster);
        ctx.npc_attack_desire(monster, victim);
        ctx.npc_set_running(victim);
        ctx.npc_reduce_current_hp(monster, 1.0, victim);
        ctx.npc_set_random_walking(monster, false);
        ctx.npc_set_running(monster);
        if let Some((x, y, z, _)) = ctx.npc_location(victim) {
            ctx.npc_move_to(monster, (x, y, z));
        }
    }
    if wave + 1 < WAVES.len() {
        arm(ctx, FORCE_NEXT, 480_000, world);
    }
    arm(ctx, DEFEATED_CHECK, 1000, world);
}

fn check_defeated(ctx: &mut QuestCtx, world: i32) {
    if !ctx.instance_alive_monsters(world).is_empty() {
        arm(ctx, DEFEATED_CHECK, 5000, world);
        return;
    }
    disarm(ctx, FORCE_NEXT, world);
    let over = ctx.instance_status(world) + 1;
    ctx.set_instance_status(world, over);
    if (over as usize) < WAVES.len() {
        arm(ctx, NEXT_WAVE, 20_000, world);
        return;
    }
    let quest_name = if ctx.instance_template(world) < FIRST_FORT_TEMPLATE {
        CASTLE_QUEST
    } else {
        FORT_QUEST
    };
    for member in ctx.instance_players(world) {
        ctx.with_player_quest(member, quest_name, |quest| {
            if quest.has_qs() && quest.is_started() && quest.is_cond(1) {
                quest.set_cond(2, false);
            }
        });
    }
    ctx.finish_instance(world, FINISH_MIN);
}

impl QuestScript for PailakaRuneCastle {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "PailakaRuneCastle"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PailakaRuneCastle"
    }
    fn instance_templates(&self) -> &[i32] {
        &TEMPLATES
    }
    fn start_npcs(&self) -> &[i32] {
        &ALL_WARDENS
    }
    fn talk_npcs(&self) -> &[i32] {
        &ALL_WARDENS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &VICTIMS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let at = ALL_WARDENS.iter().position(|&id| id == ctx.npc_id)?;
        let template = TEMPLATES[at];
        let inside = ctx
            .world
            .instances
            .allowed_instance_of(ctx.player)
            .is_some();
        let var = open_again_var(template);
        let now = ctx.world.now_millis();
        if !inside && !crate::game_loop::helpers::is_gm(ctx.world, ctx.player) {
            if template >= FIRST_FORT_TEMPLATE
                && let Some(page) = fortress_dungeon::refused(ctx)
            {
                return Some(page.to_string());
            }
            if global_vars::get_i64(ctx.world, &var, 0) > now {
                return Some("enterRestricted.html".to_string());
            }
        }
        let world = ctx.enter_instance(template)?;
        if !inside {
            global_vars::set(ctx.world, &var, now + DAY_MS);
            arm(ctx, NEXT_WAVE, 120_000, world);
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        if !TEMPLATES.contains(&ctx.instance_template(world)) {
            return None;
        }
        let page = if ctx.is_oid_dead(ctx.npc) {
            "victim-02.html"
        } else if ctx.instance_status(world) < WAVES.len() as i32 {
            "victim-01.html"
        } else {
            "victim-03.html"
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.npc_instance();
        if event == "exit"
            && VICTIMS.contains(&ctx.npc_id)
            && TEMPLATES.contains(&ctx.instance_template(world))
            && ctx.player_instance() == world
        {
            instances::exit(ctx.world, ctx.player);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((timer, world)) = event.split_once(' ') else {
            return;
        };
        let world: i32 = world.parse().unwrap_or(0);
        if !TEMPLATES.contains(&ctx.instance_template(world)) {
            return;
        }
        match timer {
            NEXT_WAVE => spawn_wave(ctx, world),
            DEFEATED_CHECK => check_defeated(ctx, world),
            // The wave was not beaten in eight minutes: the next comes too.
            FORCE_NEXT => {
                disarm(ctx, DEFEATED_CHECK, world);
                let over = ctx.instance_status(world) + 1;
                ctx.set_instance_status(world, over);
                arm(ctx, NEXT_WAVE, 1000, world);
            }
            _ => {}
        }
    }
}
