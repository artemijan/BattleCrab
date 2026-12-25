//! Crystal Caverns: the Coral Garden (instance template 165) — port of
//! `dist/game/data/scripts/instances/CrystalCaverns/CrystalCavernsCoralGarden.java`.
//! Two Crystalline Golems walk to Michaela's door, so long as whoever sent
//! them keeps by their side.
//!
//! F248: a golem that had been lost once could not be lost again, and then
//! walked the whole way by itself.

use crate::game_loop::helpers::{instance_of, player_name_or_empty};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::areas::parnassus::crystal_caverns::{
    self as caverns, ENTRANCE, MIDDLE_CENTER,
};

const MICHAELA: [i32; 4] = [25799, 26116, 26115, 26114];
const GOLEM_1: i32 = 19013;
const GOLEM_2: i32 = 19014;

const BOSS_AT: (i32, i32, i32, i32) = (144_307, 220_032, -11824, 0);
const BOSS_DOOR: i32 = 24240026;
const PLAYER_MAX_DISTANCE: f64 = 250.0;

const GOLEM_LOCATION_SUCCESSFUL: i32 = 1801202;
const GOLEM_ENTERED_THE_ZONE: i32 = 1801201;
const TRAITOR_CRYSTALLINE_GOLEM: i32 = 10307006;
const GIVEN_TO_S1: i32 = 10307005;

const ESCORT: &str = "PLAYER_OBJECT";

pub struct CoralGarden;

impl QuestScript for CoralGarden {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "CrystalCavernsCoralGarden"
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
    fn first_talk_npcs(&self) -> &[i32] {
        &[GOLEM_1, GOLEM_2]
    }
    fn route_finished_npcs(&self) -> &[i32] {
        &[GOLEM_1, GOLEM_2]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MICHAELA
    }
    fn attack_npcs(&self) -> &[i32] {
        &MICHAELA
    }
    fn instance_templates(&self) -> &[i32] {
        &[caverns::CORAL_GARDEN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == ENTRANCE {
            ctx.enter_instance(caverns::CORAL_GARDEN);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        caverns::show_clock(ctx, instance_id);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        caverns::hide_clock(ctx);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let golem = ctx.npc;
        if ctx.instance_template(ctx.npc_instance()) == caverns::CORAL_GARDEN
            && ctx.npc_script_value() == 0
        {
            ctx.set_npc_script_value(1);
            ctx.set_npc_var_int(ESCORT, ctx.player);
            let name = player_name_or_empty(ctx.world, ctx.player);
            ctx.npc_set_strings(golem, TRAITOR_CRYSTALLINE_GOLEM, GIVEN_TO_S1, Some(name));
            let route = if ctx.npc_id == GOLEM_1 {
                "gd_golem_1"
            } else {
                "gd_golem_2"
            };
            ctx.npc_start_route(golem, route);
            ctx.add_repeating_timer("LOOP_TIMER", 500, golem, 0);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        match event {
            "SUCCESS_TIMER" => ctx.instance_screen_message_npc_string(
                world,
                GOLEM_LOCATION_SUCCESSFUL,
                MIDDLE_CENTER,
                5000,
                false,
                &[],
            ),
            "LOOP_TIMER" => {
                let player = ctx.npc_var_int(ESCORT);
                let near = instance_of(ctx.world, player) == world
                    && crate::game_loop::space::distance::within_3d(
                        ctx.world,
                        npc,
                        player,
                        PLAYER_MAX_DISTANCE,
                    );
                let Some((x, y, z, _)) = ctx.npc_location(npc).filter(|_| !near) else {
                    return;
                };
                ctx.npc_cancel_route(npc);
                let aside = (x + ctx.roll(201) - 100, y + ctx.roll(301) - 150, z);
                ctx.npc_move_to(npc, aside);
                ctx.npc_set_running(npc);
                ctx.cancel_timer("LOOP_TIMER", npc, 0);
                ctx.add_timer("FAIL_TIMER", 5000, npc, 0);
            }
            "FAIL_TIMER" => {
                let home = ctx
                    .world
                    .objects
                    .get_component::<data::model::npc::Npc>(&npc)
                    .map(|n| n.spawn_loc);
                ctx.npc_stop_move(npc);
                ctx.npc_set_walking(npc);
                if let Some(home) = home {
                    ctx.npc_teleport(npc, home);
                }
                ctx.set_npc_script_value(0);
                ctx.npc_set_strings(npc, 0, 0, None);
            }
            _ => {}
        }
    }

    fn on_route_finished(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != caverns::CORAL_GARDEN {
            return;
        }
        ctx.instance_screen_message_npc_string(
            world,
            GOLEM_ENTERED_THE_ZONE,
            MIDDLE_CENTER,
            5000,
            false,
            &[],
        );
        ctx.delete_npc();
        if [GOLEM_1, GOLEM_2]
            .iter()
            .all(|&g| ctx.instance_alive_npcs(world, g).is_empty())
        {
            ctx.open_close_instance_door(world, BOSS_DOOR, true);
            let boss = caverns::pick_boss(ctx, MICHAELA);
            if let Some(boss) = ctx.spawn_in_instance(world, boss, BOSS_AT) {
                ctx.add_timer("SUCCESS_TIMER", 5000, boss, 0);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) == caverns::CORAL_GARDEN && ctx.npc_script_value() == 0 {
            ctx.set_npc_script_value(1);
            ctx.open_close_instance_door(world, BOSS_DOOR, false);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) == caverns::CORAL_GARDEN {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        }
    }
}
