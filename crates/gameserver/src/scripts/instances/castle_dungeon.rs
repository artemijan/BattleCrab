//! The castle dungeons (instance templates 13–21) — port of
//! `dist/game/data/scripts/instances/CastleDungeon/`: a party of the clan that
//! holds the castle against three gangs of prisoners, once a day for each
//! castle, for the marks quest 512 asks for.
//!
//! F251: the castle's day was forgotten with every restart.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars;
use crate::scripts::quest_kinds::residence_dungeon::{GANG_COMES_MS, ResidenceDungeon};

const TEMPLATES: [i32; 9] = [13, 14, 15, 16, 17, 18, 19, 20, 21];
/// Gludio's first, in castle order.
const WARDENS: [i32; 9] = [
    36403, 36404, 36405, 36406, 36407, 36408, 36409, 36410, 36411,
];

const DUNGEON: ResidenceDungeon = ResidenceDungeon {
    templates: &TEMPLATES,
    gangs: [
        &[25546, 25549, 25552],
        &[25553, 25554, 25557, 25560],
        &[25563, 25566, 25569],
    ],
    gang_at: (12230, -49139, -3013, 0),
    quest: "Q00512_BladeUnderFoot",
    mark: 9798,
};
const DAY_MS: i64 = 24 * 3_600_000;

const KILL_NPCS: &[i32] = &[
    25546, 25549, 25552, 25553, 25554, 25557, 25560, 25563, 25566, 25569,
];

pub struct CastleDungeon;

fn open_again_var(template: i32) -> String {
    format!("CastleDungeon_{template}")
}

impl QuestScript for CastleDungeon {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "CastleDungeon"
    }
    fn html_dir(&self) -> &'static str {
        "instances/CastleDungeon"
    }
    fn instance_templates(&self) -> &[i32] {
        &TEMPLATES
    }
    fn start_npcs(&self) -> &[i32] {
        &WARDENS
    }
    fn talk_npcs(&self) -> &[i32] {
        &WARDENS
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let at = WARDENS.iter().position(|&id| id == ctx.npc_id)?;
        let template = TEMPLATES[at];
        let inside = ctx
            .world
            .instances
            .allowed_instance_of(ctx.player)
            .is_some();
        let var = open_again_var(template);
        let now = ctx.world.now_millis();
        // Java asks the template's conditions before the script's.
        if !inside && !ctx.instance_template_conditions_pass(template) {
            return None;
        }
        if !inside
            && global_vars::get_i64(ctx.world, &var, 0) > now
            && !crate::game_loop::helpers::is_gm(ctx.world, ctx.player)
        {
            return Some("enterRestricted.html".to_string());
        }
        let world = ctx.enter_instance(template)?;
        if !inside {
            global_vars::set(ctx.world, &var, now + DAY_MS);
            ctx.add_timer(&world.to_string(), GANG_COMES_MS, 0, 0);
        }
        None
    }

    /// `spawnTask`, named by its instance, whose status is the gangs beaten.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        DUNGEON.on_timer_event(ctx, event)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        DUNGEON.on_kill(ctx)
    }
}
