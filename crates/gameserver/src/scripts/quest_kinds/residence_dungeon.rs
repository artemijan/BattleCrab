//! The residence dungeons: a party of the owning clan holds out against
//! three gangs of prisoners, one leader at a time, and those on the
//! residence's marks quest share the marks when the last one falls.
//!
//! Callers: the castle dungeons ([`super::super::instances::castle_dungeon`], for quest
//! 512) and the fortress dungeons ([`super::super::instances::fortress_dungeon`], for
//! quest 511).

use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

/// How long after a leader falls the next gang comes.
pub(in crate::scripts) const GANG_COMES_MS: u64 = 120_000;
/// The marks shared among those on the quest.
const MARKS: i64 = 2520;

/// What one kind of residence dungeon differs in.
pub(in crate::scripts) struct ResidenceDungeon {
    pub templates: &'static [i32],
    /// The gang leaders, one of each row after another.
    pub gangs: [&'static [i32]; 3],
    pub gang_at: (i32, i32, i32, i32),
    /// The marks quest, and its mark.
    pub quest: &'static str,
    pub mark: i32,
}

impl ResidenceDungeon {
    /// The gang timer: one leader of the next gang, at random.
    pub(in crate::scripts) fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world: i32 = event.parse().unwrap_or(0);
        if !self.templates.contains(&ctx.instance_template(world)) {
            return;
        }
        let gang = self.gangs[ctx.instance_status(world).clamp(0, 2) as usize];
        let leader = gang[ctx.roll(gang.len() as i32) as usize];
        ctx.spawn_in_instance(world, leader, self.gang_at);
    }

    /// A leader down: the next gang in [`GANG_COMES_MS`], or after the last
    /// one the marks and the end of the instance.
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
        let each = MARKS / hunters.len().max(1) as i64;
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
