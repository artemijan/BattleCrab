//! The seven parts of The Dimensional Warp (10801 to 10807), ports of
//! `dist/game/data/scripts/quests/Q1080N_TheDimensionalWarpPartN/`.
//!
//! Every part is the same quest for Resed: from 99, and after the part
//! before it, a hundred kills of one monster of the Dimensional Warp, for
//! experience and three hundred warp crystals, once. The parts differ in
//! the monster, the experience, and the one item some of them add.
//!
//! Each quest file holds its `DimensionalWarp` as `QUEST`; the logic is
//! here once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const RESED: i32 = 33974;
const MIN_LEVEL: i32 = 99;
const WARP_CRYSTAL: i32 = 39597;
const NEEDED: i32 = 100;

/// What one part differs from the others in.
pub(in crate::scripts) struct DimensionalWarp {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The monster to kill a hundred of, and the one the quest window counts.
    pub mob: i32,
    /// The quest variable holding the count: `killed_<mob>`.
    pub killed_var: &'static str,
    /// `addCondCompletedQuest`: the part before this one. Part 1 has none.
    pub previous: Option<&'static str>,
    pub reward_exp: i64,
    /// The one item given before the warp crystals, in the parts that have
    /// one.
    pub reward_item: Option<i32>,
}

impl QuestScript for DimensionalWarp {
    fn id(&self) -> i32 {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        self.html_dir
    }

    fn start_npcs(&self) -> &[i32] {
        &[RESED]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RESED]
    }

    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.mob)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("33974-00.htm".to_string());
        }
        if let Some(previous) = self.previous
            && !ctx.other_quest_completed(previous)
        {
            return Some(ctx.no_quest_html());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33974-02.htm" | "33974-03.htm" => {}
            "33974-04.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33974-07.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(self.reward_exp, 0);
                if let Some(item) = self.reward_item {
                    ctx.give_items(item, 1);
                }
                ctx.give_items(WARP_CRYSTAL, 300);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33974-01.htm",
            (_, 1) if ctx.is_started() => "33974-05.html",
            (_, _) if ctx.is_started() => "33974-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // Java runs `getRandomPartyMemberState(member, 1, 3, npc)` once for
        // every party member (the killer alone when solo): each run credits
        // one random member on cond 1, that member weighted 3x, if the pick
        // stands in range.
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            if !ctx.retarget_random_party_member(1, 3) {
                continue;
            }
            let killed = ctx.get_int(self.killed_var) + 1;
            ctx.set_var(self.killed_var, killed.to_string());
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if killed >= NEEDED {
                ctx.set_cond(2, true);
            }
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(self.mob, false, ctx.get_int(self.killed_var))]
    }
}
