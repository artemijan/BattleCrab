//! Ivory Tower's Research: Sea of Spores Journal (10529) — port of
//! `dist/game/data/scripts/quests/Q10529_IvoryTowersResearchSeaOfSporesJournal/`:
//! a hundred pages of a journal from the Sea of Spores, then the energy of
//! Arminus and of Arima, one after the other, for Bacon, once, from 106. F176
//! on the start button. F237: Bacon had no page for the energy once it was all
//! there, so the quest could not be ended.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::AcceptAs,
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const BACON: i32 = 33846;
const BLESSED_SCROLL_ARMOR_R_GRADE: i32 = 19448;
const FLOATING_SEA_JOURNAL: i32 = 48836;
const DISPERSING_ENERGY_OF_THE_FLOATING_SEA: i32 = 48837;
const MONSTERS_PART_1: [i32; 11] = [
    24227, 24228, 24229, 24230, 24231, 29329, 24234, 24235, 24236, 24237, 24238,
];
const ARMINUS: i32 = 29327;
const ARIMA: i32 = 29326;
const MIN_LEVEL: i32 = 106;
const ITEM_COUNT_PART_1: i32 = 100;
const ITEM_COUNT_PART_2: i32 = 2;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "disciple_bacon_q10529_02.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[("quest_accept", AcceptAs("disciple_bacon_q10529_05.htm"))];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "disciple_bacon_q10529_01.htm"),
    (ANY, At(1), "disciple_bacon_q10529_06.htm"),
    (ANY, At(2), "disciple_bacon_q10529_07.htm"),
    (ANY, At(3), "disciple_bacon_q10529_09.htm"),
    (ANY, At(4), "disciple_bacon_q10529_10.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const KILL_NPCS: &[i32] = &[
    24227, 24228, 24229, 24230, 24231, 29329, 24234, 24235, 24236, 24237, 24238, ARMINUS, ARIMA,
];

pub struct Q10529IvoryTowersResearchSeaOfSporesJournal;

impl QuestScript for Q10529IvoryTowersResearchSeaOfSporesJournal {
    fn id(&self) -> i32 {
        10529
    }

    fn name(&self) -> &'static str {
        "Q10529_IvoryTowersResearchSeaOfSporesJournal"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10529_IvoryTowersResearchSeaOfSporesJournal"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BACON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BACON]
    }

    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn quest_items(&self) -> &[i32] {
        &[FLOATING_SEA_JOURNAL, DISPERSING_ENERGY_OF_THE_FLOATING_SEA]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[BACON]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) && MONSTERS_PART_1.contains(&ctx.npc_id) {
            if ctx.give_item_randomly(FLOATING_SEA_JOURNAL, 1, ITEM_COUNT_PART_1.into(), 0.5, true)
            {
                ctx.set_cond(2, true);
            }
            return;
        }
        let mark = match ctx.npc_id {
            ARMINUS => 1,
            ARIMA => 2,
            _ => return,
        };
        if !ctx.is_cond(3) || ctx.memo_state() == mark {
            return;
        }
        ctx.set_memo_state(mark);
        if ctx.give_item_randomly(
            DISPERSING_ENERGY_OF_THE_FLOATING_SEA,
            1,
            ITEM_COUNT_PART_2.into(),
            1.0,
            true,
        ) {
            ctx.set_cond(4, true);
        }
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let page = match reply {
            1 => "03",
            2 => "04",
            3 if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                "08"
            }
            10 if ctx.is_cond(4) && ctx.player_level() >= MIN_LEVEL => {
                ctx.exit_quest(false, true);
                ctx.add_exp_and_sp(99_527_685_300, 99_527_580);
                ctx.give_items(BLESSED_SCROLL_ARMOR_R_GRADE, 1);
                "11"
            }
            _ => return,
        };
        ctx.show_html_file(&format!("disciple_bacon_q10529_{page}.htm"));
    }
}
