//! The Lost Garden Of Spirits (10830) — port of
//! `dist/game/data/scripts/quests/Q10830_TheLostGardenOfSpirits/`: a hundred
//! charges of unstable energy from the spirits of the garden, for Cyphona,
//! once, from 100 after "In Search of the Cause". F176 on the start button.
//! F237: the last button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const CYPHONIA: i32 = 34055;
const MONSTERS: [i32; 8] = [23550, 23551, 23552, 23553, 23555, 23556, 23557, 23558];
const UNSTABLE_SPIRITS_ENERGY: i32 = 45821;
const SOE: i32 = 46158;
const MIN_LEVEL: i32 = 100;

pub struct Q10830TheLostGardenOfSpirits;

impl QuestScript for Q10830TheLostGardenOfSpirits {
    fn id(&self) -> i32 {
        10830
    }

    fn name(&self) -> &'static str {
        "Q10830_TheLostGardenOfSpirits"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10830_TheLostGardenOfSpirits"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CYPHONIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CYPHONIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[UNSTABLE_SPIRITS_ENERGY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10829_InSearchOfTheCause"))
            .then(|| "34055-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34055-02.htm" | "34055-03.htm" => {}
            "34055-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34055-07.html" if ctx.is_cond(2) => {
                ctx.give_items(SOE, 1);
                ctx.add_exp_and_sp(1_637_472_704, 14_237_820);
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
            (_, _) if ctx.is_created() => "34055-01.htm",
            (_, 1) if ctx.is_started() => "34055-05.html",
            (_, _) if ctx.is_started() => "34055-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly(UNSTABLE_SPIRITS_ENERGY, 1, 100, 0.5, true) {
            ctx.set_cond(2, true);
        }
    }
}
