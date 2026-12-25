//! Bloody Good Time (10376) — port of
//! `dist/game/data/scripts/quests/Q10376_BloodyGoodTime/`: the bloody vein in
//! the Advent of Delusion, for Zenya and Casca of the Hierarchs, and what
//! Agnes and Andrei make of it, once, from 80 after "Succubus Disciples". F176
//! on the start button. The instance is [`crate::scripts::instances::advent_of_delusion`]. F237:
//! the last two pages' buttons worked at any step, and paid.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ZENYA: i32 = 32140;
const CASCA: i32 = 32139;
const AGNES: i32 = 31588;
const ANDREI: i32 = 31292;
const MOB_BLOODY_VEIN: i32 = 27481;
const MIN_LEVEL: i32 = 80;
const EXP_REWARD: i32 = 121297500;
const SP_REWARD: i32 = 29111;
const REWARD_MAGIC_RUNE_CLIP: (i32, i64) = (32700, 1);
const RETURN_LOC: (i32, i32, i32) = (178648, -84903, -7216);
const WELL_DONE_I_WAS_RIGHT_TO_ENTRUST_THIS_TO_YOU: i32 = 537651;

pub struct Q10376BloodyGoodTime;

impl QuestScript for Q10376BloodyGoodTime {
    fn id(&self) -> i32 {
        10376
    }

    fn name(&self) -> &'static str {
        "Q10376_BloodyGoodTime"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10376_BloodyGoodTime"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ZENYA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ZENYA, CASCA, AGNES, ANDREI]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[MOB_BLOODY_VEIN]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[CASCA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("noLevel.html".to_string())
        } else if !ctx.other_quest_completed("Q10375_SuccubusDisciples") {
            Some("restriction.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32140-02.htm" | "32139-03.html" | "32139-05.html" | "32139-07.html"
            | "32139-08.html" | "32139-09.html" | "31588-02.html" | "31292-02.htm" => {}
            "32140-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32139-02.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "return" if ctx.is_cond(3) => {
                if crate::game_loop::client::user_commands::in_combat(ctx.world, ctx.player) {
                    ctx.show_screen_message(
                        "You cannot teleport when you in combat status.",
                        2,
                        5000,
                    );
                    return None;
                }
                ctx.set_cond(2, false);
                ctx.leave_instance_to(RETURN_LOC);
                return None;
            }
            "31588-03.html" if ctx.is_cond(5) => {
                ctx.set_cond(6, true);
            }
            "31292-03.html" if ctx.is_cond(6) => {
                ctx.add_exp_and_sp(EXP_REWARD.into(), SP_REWARD.into());
                let npc = ctx.npc;
                ctx.npc_say_known_of(npc, WELL_DONE_I_WAS_RIGHT_TO_ENTRUST_THIS_TO_YOU);
                ctx.give_items(REWARD_MAGIC_RUNE_CLIP.0, REWARD_MAGIC_RUNE_CLIP.1);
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
            (ZENYA, _) if ctx.is_created() && ctx.is_in_category("FOURTH_CLASS_GROUP") => {
                "32140-01.htm"
            }
            (ZENYA, _) if ctx.is_created() => "32140-03.html",
            (ZENYA, _) if ctx.is_started() => "32140-07.html",
            (CASCA, 1) if ctx.is_started() => "32139-01.html",
            (CASCA, 2) if ctx.is_started() => "32139-03.html",
            (CASCA, 3) if ctx.is_started() => "32139-04.html",
            (CASCA, 4) if ctx.is_started() => "32139-06.html",
            (AGNES, 5) if ctx.is_started() => "31588-01.html",
            (AGNES, 6) if ctx.is_started() => "31588-03.html",
            (ANDREI, 6) if ctx.is_started() => "31292-01.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(3) {
            ctx.set_cond(4, true);
        }
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32139.html".to_string())
    }
}
