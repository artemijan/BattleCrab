//! Day of Liberation (10382) — port of
//! `dist/game/data/scripts/quests/Q10382_DayOfLiberation/`: the common Tauti
//! for Sizrak. F176 on the start button. F226: it paid at any step, and one
//! player of the whole channel was told of Tauti's death.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::q10381_to_the_seed_of_hellfire;

const QUEST_NAME: &str = "Q10382_DayOfLiberation";

const SIZRAK: i32 = 33669;
const TAUTI: i32 = 29236;
const TAUTIS_BRACELET: i32 = 35293;
const MIN_LEVEL: i32 = 97;

pub struct Q10382DayOfLiberation;

impl QuestScript for Q10382DayOfLiberation {
    fn id(&self) -> i32 {
        10382
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10382_DayOfLiberation"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TAUTI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_level() < MIN_LEVEL {
            "sofa_sizraku_q10382_04.html"
        } else if !ctx.other_quest_completed(q10381_to_the_seed_of_hellfire::QUEST_NAME) {
            "sofa_sizraku_q10382_05.html"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "sofa_sizraku_q10382_02.htm" | "sofa_sizraku_q10382_09.html" => {}
            "sofa_sizraku_q10382_03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "sofa_sizraku_q10382_10.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(951_127_800, 435_041_400);
                ctx.give_adena(3_256_740, true);
                ctx.give_items(TAUTIS_BRACELET, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "sofa_sizraku_q10382_01.htm"
        } else if ctx.is_completed() {
            "sofa_sizraku_q10382_06.html"
        } else if ctx.is_cond(1) {
            "sofa_sizraku_q10382_07.html"
        } else {
            "sofa_sizraku_q10382_08.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, true) {
            ctx.retarget(member);
            if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}
