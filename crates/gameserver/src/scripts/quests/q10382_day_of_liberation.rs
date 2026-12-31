//! Day of Liberation (10382) — port of
//! `dist/game/data/scripts/quests/Q10382_DayOfLiberation/`: the common Tauti
//! for Sizrak. F176 on the start button. F226: it paid at any step, and one
//! player of the whole channel was told of Tauti's death.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10381_to_the_seed_of_hellfire;

const QUEST_NAME: &str = "Q10382_DayOfLiberation";

const SIZRAK: i32 = 33669;
const TAUTI: i32 = 29236;
const TAUTIS_BRACELET: i32 = 35293;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "sofa_sizraku_q10382_04.html"),
    (
        Finished(q10381_to_the_seed_of_hellfire::QUEST_NAME),
        "sofa_sizraku_q10382_05.html",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "sofa_sizraku_q10382_01.htm"),
    (ANY, At(1), "sofa_sizraku_q10382_07.html"),
    (ANY, Started, "sofa_sizraku_q10382_08.html"),
    (ANY, Completed, "sofa_sizraku_q10382_06.html"),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "sofa_sizraku_q10382_02.htm" | "sofa_sizraku_q10382_09.html" => {}
            "sofa_sizraku_q10382_03.html" => {
                ctx.accept_quest()?;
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_near_npc(ctx, true);
    }
}
