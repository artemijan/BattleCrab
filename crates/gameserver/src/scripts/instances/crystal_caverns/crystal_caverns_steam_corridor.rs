//! Crystal Caverns: the Steam Corridor (instance template 164) — port of
//! `dist/game/data/scripts/instances/CrystalCaverns/CrystalCavernsSteamCorridor.java`.
//! Eighteen rooms in six rows. Their monsters show when someone walks in, the
//! row's last room opens the portal to the next, and room after room the fire
//! comes behind.
//!
//! F248: the sixth portal was never shut, being left out of the list, and the
//! last room opened the fifth once more: Kechi's hall could be reached with
//! nobody in it.

use crate::game_loop::npc::spawn_scripts::SpawnActivity;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones::set_teleport_zone_enabled;
use crate::scripts::ai::areas::parnassus::crystal_caverns::{
    self as caverns, ENTRANCE, MIDDLE_CENTER,
};

const KECHI: [i32; 4] = [25797, 26113, 26112, 26111];
const VICIOUS: [i32; 3] = [23014, 23016, 23015];
const SPIRIT_PROTECTOR: i32 = 23013;
const FIRE_REGION: i32 = 19161;
const PLAYER_DETECTOR: i32 = 19075;
const TRAP_1: i32 = 19011;
const TRAP_2: i32 = 19012;

const FIRE_SKILL_1: (i32, i32) = (14373, 1);
const FIRE_SKILL_2: (i32, i32) = (14373, 2);
const FIRE_SKILL_3: (i32, i32) = (14197, 1);
const TRAP_SKILL_1: (i32, i32) = (14180, 1);
const TRAP_SKILL_2: (i32, i32) = (14181, 1);
const TRAP_SKILL_3: (i32, i32) = (14372, 1);

const BOSS_AT: (i32, i32, i32, i32) = (154_078, 215_125, -12140, 0);

/// How many must fall in the last room of each row.
const KILL_TARGETS: [i64; 6] = [5, 12, 3, 18, 5, 20];

const PORTAL_IS_OPEN: i32 = 1801200;

pub struct SteamCorridor;

fn portal(row: i32) -> String {
    format!("24_24_fire_telezone_0{row}")
}

/// `onInstanceCreated` and `onSpawn`.
fn set_up(ctx: &mut QuestCtx, world: i32) {
    ctx.set_instance_status(world, 1);
    for row in 1..=6 {
        set_teleport_zone_enabled(ctx.world, world, &portal(row), false);
    }
    for id in VICIOUS.into_iter().chain([SPIRIT_PROTECTOR]) {
        for npc in ctx.instance_alive_npcs(world, id) {
            ctx.npc_set_targetable(npc, false);
            ctx.npc_disable_core_ai(npc);
            ctx.npc_set_invisible(npc, true);
        }
    }
    for fire in ctx.instance_alive_npcs(world, FIRE_REGION) {
        let limit = ctx.npc_param_int(fire, "Limit_Time", 0);
        if limit > 0 {
            ctx.add_timer("FIRE_REGION_TIMER_1", limit as u64 * 3000, fire, 0);
        }
        ctx.npc_set_targetable(fire, false);
        ctx.npc_set_invul(fire, true);
        // `setRandomAnimation(false)`, `setRandomWalking(false)`.
        let still = SpawnActivity {
            random_walk: false,
            random_animation: false,
            return_home: true,
        };
        ctx.world.objects.add_components(&fire, still);
        ctx.npc_disable_core_ai(fire);
    }
}

impl QuestScript for SteamCorridor {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "CrystalCavernsSteamCorridor"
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
    fn attack_npcs(&self) -> &[i32] {
        &[TRAP_1, TRAP_2]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[23014, 23016, 23015, 25797, 26113, 26112, 26111]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[PLAYER_DETECTOR]
    }
    fn instance_templates(&self) -> &[i32] {
        &[caverns::STEAM_CORRIDOR]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == ENTRANCE {
            ctx.enter_instance(caverns::STEAM_CORRIDOR);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if ctx.instance_status(instance_id) == 0 {
            set_up(ctx, instance_id);
        }
        caverns::show_clock(ctx, instance_id);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        caverns::hide_clock(ctx);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "FIRE_REGION_TIMER_1" => {
                ctx.npc_do_cast(npc, npc, FIRE_SKILL_1);
                ctx.add_timer("FIRE_REGION_TIMER_2", 10_000, npc, 0);
            }
            "FIRE_REGION_TIMER_2" => {
                ctx.npc_do_cast(npc, npc, FIRE_SKILL_2);
                ctx.add_timer("FIRE_REGION_TIMER_3", 10_000, npc, 0);
            }
            "FIRE_REGION_TIMER_3" => {
                ctx.npc_do_cast(npc, npc, FIRE_SKILL_3);
                ctx.add_timer("FIRE_REGION_TIMER_3", 1000, npc, 0);
            }
            "TRAP_REACT_TIMER" if !ctx.is_oid_dead(npc) => {
                let left = ctx.npc_var_int("TIMER_VAL") - 1;
                ctx.set_npc_var_int("TIMER_VAL", left);
                if left > 0 {
                    ctx.npc_say_text(&format!(" {left}"));
                } else {
                    let skill = if ctx.roll(10) >= 8 {
                        TRAP_SKILL_3
                    } else if ctx.npc_id == TRAP_1 {
                        TRAP_SKILL_1
                    } else {
                        TRAP_SKILL_2
                    };
                    ctx.npc_do_cast(npc, npc, skill);
                }
                ctx.add_timer("TRAP_REACT_TIMER", 1000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let trap = ctx.npc;
        if ctx.instance_template(ctx.npc_instance()) == caverns::STEAM_CORRIDOR
            && ctx.npc_script_value() == 0
        {
            ctx.set_npc_script_value(1);
            ctx.add_timer("TRAP_REACT_TIMER", 1000, trap, 0);
        }
    }

    /// The room wakes.
    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let (detector, world) = (ctx.npc, ctx.npc_instance());
        if ctx.player == 0
            || ctx.npc_script_value() != 0
            || ctx.instance_template(world) != caverns::STEAM_CORRIDOR
        {
            return;
        }
        ctx.set_npc_script_value(1);
        let room = ctx.npc_param_int(detector, "Terri_ID", 0);
        for npc in ctx.visible_npcs(detector, Some(2000)) {
            let id = crate::game_loop::npc::npc_id_of(ctx.world, npc).unwrap_or(0);
            if (id == SPIRIT_PROTECTOR || VICIOUS.contains(&id))
                && ctx.npc_param_int(npc, "Terri_ID", 0) == room
            {
                ctx.npc_set_targetable(npc, true);
                ctx.npc_enable_core_ai(npc);
                ctx.npc_set_invisible(npc, false);
            }
        }
        let trap = if ctx.npc_param_int(detector, "MobType", 0) == 0 {
            TRAP_1
        } else {
            TRAP_2
        };
        if let Some(at) = ctx.npc_location(detector) {
            let mut set = 0;
            // Java rolls anew before each; `addSpawn`'s random offset, 50 to
            // 100 off on each axis.
            while set < ctx.roll(5) {
                if let Some(trap) = ctx.add_spawn(trap, at, true, 0, world) {
                    ctx.set_npc_var_int_of(trap, "TIMER_VAL", 4);
                }
                set += 1;
            }
        }
        ctx.delete_npc();
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != caverns::STEAM_CORRIDOR {
            return;
        }
        if KECHI.contains(&ctx.npc_id) {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
            return;
        }
        let row = ctx.instance_status(world);
        if !(1..=6).contains(&row) || ctx.npc_param_int(npc, "last_checker", 0) != 1 {
            return;
        }
        let killed = ctx.instance_param(world, "KILL_COUNT") + 1;
        if killed < KILL_TARGETS[row as usize - 1] {
            ctx.set_instance_param(world, "KILL_COUNT", killed);
            return;
        }
        ctx.set_instance_param(world, "KILL_COUNT", 0);
        ctx.set_instance_status(world, row + 1);
        set_teleport_zone_enabled(ctx.world, world, &portal(row), true);
        ctx.instance_screen_message_npc_string(
            world,
            PORTAL_IS_OPEN,
            MIDDLE_CENTER,
            4000,
            false,
            &[],
        );
        ctx.spawn_instance_group(world, &format!("innadril23_mb2422_pt{row}m1"));
        if row == 6 {
            let boss = caverns::pick_boss(ctx, KECHI);
            ctx.spawn_in_instance(world, boss, BOSS_AT);
        }
    }
}
