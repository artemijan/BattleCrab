use crate::game_loop::helpers::is_gm;
use crate::game_loop::quests::QuestCtx;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::upkeep::global_vars;
use commons::number::ToNumber;
use network::server_packets::quest_sounds;

const GANG_COMES_MS: u64 = 120_000;
/// The total, shared among those on the quest.
const MARKS: i64 = 2520;

pub(in crate::scripts) struct ResidenceDungeon {
    pub templates: &'static [i32],
    pub gangs: [&'static [i32]; 3],
    pub gang_at: (i32, i32, i32, i32),
    pub refused: fn(&QuestCtx) -> Option<&'static str>,
    pub quest: &'static str,
    pub mark: i32,
}

impl ResidenceDungeon {
    pub(in crate::scripts) fn on_talk(&self, ctx: &mut QuestCtx, template: i32) -> Option<String> {
        let inside = ctx.has_instance_to_return_to();
        let open_again = format!("{}_{template}", ctx.quest_name());
        let now = ctx.world.now_millis();
        if !inside && !ctx.instance_template_conditions_pass(template) {
            return None;
        }
        if !inside && !is_gm(ctx.world, ctx.player) {
            if let Some(page) = (self.refused)(ctx) {
                return Some(page.to_string());
            }
            if global_vars::get_i64(ctx.world, &open_again, 0) > now {
                return Some("enterRestricted.html".to_string());
            }
        }
        let world = ctx.enter_instance(template)?;
        if !inside {
            global_vars::set(ctx.world, &open_again, &(now + MILLIS_PER_DAY));
            ctx.add_timer(&world.to_string(), GANG_COMES_MS, 0, 0);
        }
        None
    }

    pub(in crate::scripts) fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world: i32 = event.parse().unwrap_or(0);
        if !self.templates.contains(&ctx.instance_template(world)) {
            return;
        }
        let gang = self.gangs[ctx.instance_status(world).clamp(0, 2).to_usize()];
        let leader = *ctx.pick(gang);
        ctx.spawn_in_instance(world, leader, self.gang_at);
    }

    pub(in crate::scripts) fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if !self.templates.contains(&ctx.instance_template(world)) {
            return;
        }
        if !self.gangs[2].contains(&ctx.npc_id) {
            ctx.set_instance_status(world, ctx.instance_status(world) + 1);
            ctx.add_timer(&world.to_string(), GANG_COMES_MS, 0, 0);
            return;
        }
        let mut hunters = ctx.instance_players(world);
        hunters.retain(|&p| ctx.with_player_quest(p, self.quest, |q| q.is_cond(1)) == Some(true));
        let each = MARKS / hunters.len().max(1).to_i64();
        for hunter in hunters {
            ctx.with_player_quest(hunter, self.quest, |quest| {
                quest.give_items(self.mark, each);
                quest.play_sound(quest_sounds::ITEMGET);
            });
        }
        let minutes = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, minutes);
    }
}
