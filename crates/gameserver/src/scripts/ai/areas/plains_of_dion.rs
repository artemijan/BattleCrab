use crate::game_loop::npc::ai;
use crate::game_loop::npc::say::npc_say_param;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::maybe_position;
use commons::number::ToNumber;
use data::model::components::combat::AttackState;

const DELU_LIZARDMEN: [i32; 3] = [21104, 21105, 21107];

/// Lines 0 and 1 carry the attacker's name as `$s1`.
const MONSTERS_MSG: [i32; 5] = [1_000_288, 1_000_388, 1_000_389, 1_000_390, 1_000_391];

const ASSIST_MSG: [i32; 3] = [1_000_392, 1_000_394, 99702];

pub struct PlainsOfDion;

impl QuestScript for PlainsOfDion {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PlainsOfDion"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/PlainsOfDion"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &DELU_LIZARDMEN
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.npc_script_value() != 0 {
            return;
        }
        let attacker_name = ctx.player_name();
        let i = ctx.roll(5).to_usize();
        if i < 2 {
            npc_say_param(ctx.world, ctx.npc, MONSTERS_MSG[i], Some(&attacker_name));
        } else {
            npc_say_param(ctx.world, ctx.npc, MONSTERS_MSG[i], None);
        }

        let help_range = ctx
            .world
            .data
            .npc_data
            .get(ctx.npc_id)
            .map_or(0, |t| t.clan_help_range);
        let Some(origin) = maybe_position(ctx.world, ctx.npc) else {
            return;
        };
        let now = ctx.world.tick;
        let helpers: Vec<i32> = ctx
            .visible_npcs(ctx.npc, Some(help_range))
            .into_iter()
            .filter(|&n| {
                crate::game_loop::npc::npc_id_of(ctx.world, n)
                    .is_some_and(|id| DELU_LIZARDMEN.contains(&id))
                    && !ctx.is_oid_dead(n)
                    && ctx
                        .world
                        .objects
                        .get_component::<AttackState>(&n)
                        .is_none_or(|a| a.attack_end_tick <= now)
            })
            .collect();
        for helper in helpers {
            let sees = maybe_position(ctx.world, helper).is_some_and(|hp| {
                ctx.world
                    .geo
                    .can_see_target(origin.x, origin.y, origin.z, hp.x, hp.y, hp.z)
            });
            if !sees {
                continue;
            }
            ai::seed_attack(ctx.world, helper, ctx.player);
            let assist = *ctx.pick(&ASSIST_MSG);
            npc_say_param(ctx.world, helper, assist, None);
        }
        ctx.set_npc_script_value(1);
    }
}
