//! Crystal Caverns: the Emerald Square (instance template 163) — port of
//! `dist/game/data/scripts/instances/CrystalCaverns/CrystalCavernsEmeraldSquare.java`.
//! Nine Water Cannons, one after another, each with more and more to guard it
//! the longer it stands; behind the last two, a pair of Veridans.
//!
//! F248: a Stronghold Fragment does no damage, and so never counted as the
//! blow that sets a cannon off. The plain Veridan did not shut the gate when
//! struck. (No NPC and no drop gives the fragment, 17606.)

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::areas::parnassus::crystal_caverns::{
    self as caverns, ENTRANCE, MIDDLE_CENTER,
};

const VERIDAN: [i32; 4] = [25796, 26107, 26106, 26105];
const WATER_CANNON: i32 = 19008;
const WATER_CANNON_SKILL: i32 = 19009;
/// Protector, intruder and attacker: they go with their cannon.
const GARRISON: [i32; 3] = [23012, 23010, 23011];

const DESTROY_SKILL: i32 = 12003;
const WATER_CANNON_ATTACK: (i32, i32) = (14179, 1);

const BOSS_SPAWNS: [(i32, i32, i32, i32); 2] = [
    (152_745, 145_957, -12584, 16446),
    (152_816, 145_968, -12633, 16446),
];
const RAID_DOOR_1: i32 = 24220005;
const RAID_DOOR_2: i32 = 24220006;

const STRONGHOLD_S1_DESTROYED: i32 = 1801198;
const ENTRY_ACCESSED: i32 = 1801199;

const DESTROYED_BY_SKILL: &str = "IS_DESTROY_ACTIVATED";
const SUPPORT: &str = "SUPPORT_VALUE";
const OPEN_TO_ATTACK: &str = "PREVIOUS_BASE_DESTROYED";

/// Creatures regenerate every three seconds.
const REGEN_MS: u64 = 3000;

/// The cannons that stand bare once cannon `base` is gone.
fn next_bases(base: i32) -> &'static [i32] {
    match base {
        1 => &[2],
        2 => &[3],
        3 => &[4],
        4 => &[5, 6],
        5 | 6 => &[7],
        7 => &[8, 9],
        _ => &[],
    }
}

pub struct EmeraldSquare;

fn base_of(ctx: &QuestCtx, cannon: i32) -> i32 {
    ctx.npc_param_int(cannon, "base_id", -1)
}

fn cannon_falls(ctx: &mut QuestCtx, world: i32) {
    let cannon = ctx.npc;
    let base = base_of(ctx, cannon);
    ctx.npc_set_display_effect(cannon, 4);
    ctx.instance_screen_message_npc_string(
        world,
        STRONGHOLD_S1_DESTROYED,
        MIDDLE_CENTER,
        4000,
        false,
        &[&base.to_string()],
    );
    for npc in ctx.visible_npcs(cannon, Some(400)) {
        let id = crate::game_loop::npc::npc_id_of(ctx.world, npc);
        if id.is_some_and(|id| GARRISON.contains(&id)) && !ctx.is_oid_dead(npc) {
            ctx.npc_do_die(npc, 0);
        }
    }
    for other in ctx.instance_alive_npcs(world, WATER_CANNON) {
        if next_bases(base).contains(&base_of(ctx, other)) {
            ctx.set_npc_var_int_of(other, OPEN_TO_ATTACK, 1);
            ctx.npc_set_targetable(other, true);
        }
    }
    if base != 8 && base != 9 {
        return;
    }
    let fallen = ctx.instance_param(world, "MAIN_TARGETS_KILLED") + 1;
    ctx.set_instance_param(world, "MAIN_TARGETS_KILLED", fallen);
    if fallen == 2 {
        ctx.instance_screen_message_npc_string(
            world,
            ENTRY_ACCESSED,
            MIDDLE_CENTER,
            4000,
            false,
            &[],
        );
        ctx.open_close_instance_door(world, RAID_DOOR_1, true);
        ctx.open_close_instance_door(world, RAID_DOOR_2, true);
        let boss = caverns::pick_boss(ctx, VERIDAN);
        for at in BOSS_SPAWNS {
            ctx.spawn_in_instance(world, boss, at);
        }
    }
}

impl QuestScript for EmeraldSquare {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "CrystalCavernsEmeraldSquare"
    }
    fn html_dir(&self) -> &'static str {
        "instances/CrystalCaverns"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[WATER_CANNON, 25796, 26107, 26106, 26105]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[WATER_CANNON, 25796, 26107, 26106, 26105]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[WATER_CANNON]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[WATER_CANNON_SKILL]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[WATER_CANNON]
    }
    fn instance_templates(&self) -> &[i32] {
        &[caverns::EMERALD_SQUARE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == ENTRANCE {
            ctx.enter_instance(caverns::EMERALD_SQUARE);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if ctx.instance_param(instance_id, "armed") == 0 {
            ctx.set_instance_param(instance_id, "armed", 1);
            // `onSpawn`.
            for cannon in ctx.instance_alive_npcs(instance_id, WATER_CANNON) {
                let base = base_of(ctx, cannon);
                if base != 1 {
                    ctx.npc_set_targetable(cannon, false);
                }
                ctx.add_timer("HP_REGEN_TIMER", 10_000, cannon, 0);
                if base > 0 {
                    let ms = base as u64 * 60_000;
                    ctx.add_timer("SUPPORT_SPAWN_TIMER", ms, cannon, 0);
                }
            }
        }
        caverns::show_clock(ctx, instance_id);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        caverns::hide_clock(ctx);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            // `addFixedValue(REGENERATE_HP_RATE, base * 1000)`.
            "HP_REGEN_TIMER" => {
                let base = match base_of(ctx, npc) {
                    6 => 5,
                    base => base,
                };
                let healed = f64::from(base) * 1000.0;
                ctx.restore_hp_fraction(npc, healed / ctx.npc_max_hp(npc).max(1.0));
                ctx.add_timer("HP_REGEN_TIMER", REGEN_MS, npc, 0);
            }
            "SUPPORT_SPAWN_TIMER" => {
                let wave = ctx.npc_var_int(SUPPORT) + 1;
                if wave > 3 {
                    return;
                }
                ctx.set_npc_var_int(SUPPORT, wave);
                if let Some(group) = ctx.npc_param(npc, &format!("SupportMaker{wave}")) {
                    ctx.spawn_instance_group(world, &group);
                }
                if ctx.npc_var_int(OPEN_TO_ATTACK) == 0 {
                    ctx.add_timer("SUPPORT_SPAWN_TIMER", 60_000, npc, 0);
                }
            }
            "CANNON_LOOP_ATTACK" => {
                if ctx.npc_hp_ratio() <= 0.3
                    || (ctx.npc_var_int(DESTROYED_BY_SKILL) == 0 && ctx.roll(10) >= 2)
                {
                    return;
                }
                let Some(at) = ctx.npc_location(npc) else {
                    return;
                };
                // `addSpawn(…, randomOffset = true, …)`: 50 to 100 off on each axis.
                if let Some(jet) = ctx.add_spawn(WATER_CANNON_SKILL, at, true, 0, world)
                    && !ctx.npc_do_cast(jet, jet, WATER_CANNON_ATTACK)
                {
                    ctx.delete_npc_of(jet);
                }
            }
            "SUICIDE_TIMER" => {
                // A death without a killer raises no `onKill`, so in Java the
                // chain of cannons stopped here (F248).
                ctx.npc_do_die(npc, 0);
                cannon_falls(ctx, world);
            }
            _ => {}
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let npc = ctx.npc;
        if ctx.player != 0
            && ctx.npc_script_value() == 0
            && ctx.instance_template(ctx.npc_instance()) == caverns::EMERALD_SQUARE
        {
            ctx.set_npc_script_value(1);
            ctx.npc_set_display_effect(npc, 1);
            ctx.add_repeating_timer("CANNON_LOOP_ATTACK", 1000, npc, 0);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        let npc = ctx.npc;
        if skill_id == DESTROY_SKILL
            && targets.contains(&npc)
            && ctx.npc_var_int(DESTROYED_BY_SKILL) == 0
            && ctx.instance_template(ctx.npc_instance()) == caverns::EMERALD_SQUARE
        {
            ctx.set_npc_var_int(DESTROYED_BY_SKILL, 1);
            ctx.npc_set_display_effect(npc, 2);
            ctx.add_timer("SUICIDE_TIMER", 60_000, npc, 0);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == WATER_CANNON_ATTACK.0
            && ctx.instance_template(ctx.npc_instance()) == caverns::EMERALD_SQUARE
        {
            ctx.delete_npc();
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != caverns::EMERALD_SQUARE {
            return;
        }
        if ctx.npc_id != WATER_CANNON {
            if ctx.npc_var_int("CLOSED_DOORS") == 0 {
                ctx.set_npc_var_int("CLOSED_DOORS", 1);
                ctx.open_close_instance_door(world, RAID_DOOR_2, false);
            }
        } else if ctx.npc_var_int(DESTROYED_BY_SKILL) == 0 {
            let look = if ctx.npc_hp_ratio() < 0.3 { 3 } else { 1 };
            ctx.npc_set_display_effect(npc, look);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != caverns::EMERALD_SQUARE {
            return;
        }
        if ctx.npc_id == WATER_CANNON {
            cannon_falls(ctx, world);
        } else if VERIDAN
            .iter()
            .all(|&v| ctx.instance_alive_npcs(world, v).is_empty())
        {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        } else {
            ctx.instance_set_reenter_time(world);
        }
    }
}
