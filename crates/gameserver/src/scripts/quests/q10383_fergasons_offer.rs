use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10381_to_the_seed_of_hellfire;

pub const QUEST_NAME: &str = "Q10383_FergasonsOffer";

const SIZRAK: i32 = 33669;
const AKU: i32 = 33671;
const FERGASON: i32 = 33681;
const MONSTERS: [i32; 14] = [
    23213, 23214, 23215, 23216, 23217, 23218, 23219, 23227, 23228, 23229, 23230, 23231, 23232,
    23237,
];
const UNSTABLE_PETRA: i32 = 34958;
const MIN_LEVEL: i32 = 97;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "sofa_sizraku_q10383_04.html"),
    (
        Finished(q10381_to_the_seed_of_hellfire::QUEST_NAME),
        "sofa_sizraku_q10383_07.html",
    ),
];

const TALK: &[TalkPage] = &[
    (SIZRAK, Created, "sofa_sizraku_q10383_01.htm"),
    (SIZRAK, Started, "sofa_sizraku_q10383_06.html"),
    (SIZRAK, Completed, "sofa_sizraku_q10383_05.html"),
    (FERGASON, At(1), "maestro_ferguson_q10383_01.html"),
    (FERGASON, Started, "maestro_ferguson_q10383_05.html"),
    (AKU, At(3), "sofa_aku_q10383_02.html"),
    (ANY, Started, "sofa_aku_q10383_01.html"),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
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
                ctx.accept_quest()?;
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect(ctx, 2, (UNSTABLE_PETRA, 20, 0.75), true);
    }
}
