//! The castle dungeons (instance templates 13–21) — port of
//! `dist/game/data/scripts/instances/CastleDungeon/`: a party of the clan that
//! holds the castle against three gangs of prisoners, once a day for each
//! castle, for the marks quest 512 asks for.
//!
//! F251: the castle's day was forgotten with every restart.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars;
use crate::network::server_packets::quest_sounds;

const TEMPLATES: [i32; 9] = [13, 14, 15, 16, 17, 18, 19, 20, 21];
/// Gludio's first, in castle order.
const WARDENS: [i32; 9] = [
    36403, 36404, 36405, 36406, 36407, 36408, 36409, 36410, 36411,
];
/// The gang leaders, one of each row after another.
const GANGS: [&[i32]; 3] = [
    &[25546, 25549, 25552],
    &[25553, 25554, 25557, 25560],
    &[25563, 25566, 25569],
];
const GANG_AT: (i32, i32, i32, i32) = (12230, -49139, -3013, 0);
const GANG_COMES_MS: u64 = 120_000;

const QUEST: &str = "Q00512_BladeUnderFoot";
const MARK: i32 = 9798;
/// Shared among those on the quest.
const MARKS: i64 = 2520;
const DAY_MS: i64 = 24 * 3_600_000;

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
        &[
            25546, 25549, 25552, 25553, 25554, 25557, 25560, 25563, 25566, 25569,
        ]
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
        let world: i32 = event.parse().unwrap_or(0);
        if !TEMPLATES.contains(&ctx.instance_template(world)) {
            return;
        }
        let gang = GANGS[ctx.instance_status(world).clamp(0, 2) as usize];
        let leader = gang[ctx.roll(gang.len() as i32) as usize];
        ctx.spawn_in_instance(world, leader, GANG_AT);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if !TEMPLATES.contains(&ctx.instance_template(world)) {
            return;
        }
        if !GANGS[2].contains(&ctx.npc_id) {
            ctx.set_instance_status(world, ctx.instance_status(world) + 1);
            ctx.add_timer(&world.to_string(), GANG_COMES_MS, 0, 0);
            return;
        }
        let mut hunters = ctx.instance_players(world);
        hunters.retain(|&p| ctx.with_player_quest(p, QUEST, |q| q.is_cond(1)) == Some(true));
        let each = MARKS / hunters.len().max(1) as i64;
        for hunter in hunters {
            ctx.with_player_quest(hunter, QUEST, |quest| {
                quest.give_items(MARK, each);
                quest.play_sound(quest_sounds::ITEMGET);
            });
        }
        let minutes = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, minutes);
    }
}
