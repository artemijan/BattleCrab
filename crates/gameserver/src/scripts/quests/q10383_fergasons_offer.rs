//! Fergason's Offer (10383) — port of
//! `dist/game/data/scripts/quests/Q10383_FergasonsOffer/`: twenty Unstable
//! Petras for Aku. F176 on the start button. F226: it paid at any step, the
//! Zofan of the southern district, where Fergason sends the player, had no
//! petra, and Aku and Fergason were silent at a step each.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10381_to_the_seed_of_hellfire;

pub const QUEST_NAME: &str = "Q10383_FergasonsOffer";

const SIZRAK: i32 = 33669;
const AKU: i32 = 33671;
const FERGASON: i32 = 33681;
const MONSTERS: [i32; 14] = [
    23213, // Beggar Zofan
    23214, // Beggar Zofan
    23215, // Zofan
    23216, // Zofan
    23217, // Young Zofan
    23218, // Young Zofan
    23219, // Engineer Zofan
    23227, // Beggar Zofan
    23228, // Beggar Zofan
    23229, // Zofan
    23230, // Zofan
    23231, // Young Zofan
    23232, // Young Zofan
    23237, // Engineer Zofan
];
const UNSTABLE_PETRA: i32 = 34958;
const MIN_LEVEL: i32 = 97;

pub struct Q10383FergasonsOffer;

impl QuestScript for Q10383FergasonsOffer {
    fn id(&self) -> i32 {
        10383
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10383_FergasonsOffer"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIZRAK, AKU, FERGASON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[UNSTABLE_PETRA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_level() < MIN_LEVEL {
            "sofa_sizraku_q10383_04.html"
        } else if !ctx.other_quest_completed(q10381_to_the_seed_of_hellfire::QUEST_NAME) {
            "sofa_sizraku_q10383_07.html"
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
            "sofa_sizraku_q10383_02.htm"
            | "maestro_ferguson_q10383_02.html"
            | "maestro_ferguson_q10383_03.html" => {}
            "sofa_sizraku_q10383_03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "maestro_ferguson_q10383_04.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "sofa_aku_q10383_03.html" if ctx.is_cond(3) => {
                ctx.take_items(UNSTABLE_PETRA, -1);
                ctx.add_exp_and_sp(951_127_800, 435_041_400);
                ctx.give_adena(3_256_740, true);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (SIZRAK, _) if ctx.is_created() => "sofa_sizraku_q10383_01.htm",
            (SIZRAK, _) if ctx.is_completed() => "sofa_sizraku_q10383_05.html",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (SIZRAK, _) => "sofa_sizraku_q10383_06.html",
            (FERGASON, 1) => "maestro_ferguson_q10383_01.html",
            (FERGASON, _) => "maestro_ferguson_q10383_05.html",
            (AKU, 3) => "sofa_aku_q10383_02.html",
            _ => "sofa_aku_q10383_01.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(2) && ctx.give_item_randomly(UNSTABLE_PETRA, 1, 20, 0.75, true) {
            ctx.set_cond(3, true);
        }
    }
}
