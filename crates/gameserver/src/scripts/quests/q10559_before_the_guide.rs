//! Before The Guide (10559) — port of
//! `dist/game/data/scripts/quests/Q10559_BeforeTheGuide/`: the Monk of Chaos
//! sends a new knight on to Herphah in Aden, once. F176 on the start button.
//! F237: it asks for "Hidden in Chaos" (10558), which is an empty shell in
//! Java, so nobody could begin; the awakening before it (10556 or 10557) is
//! asked for instead. Herphah's last page was never shown.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Press::AcceptAs,
    TalkPage,
    When::{Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MONK_OF_CHAOS: i32 = 33880;
const HERPHAH: i32 = 34362;
const BALTHUS_KNIGHT_BRACLET: i32 = 48277;

/// The buttons on its pages.
const BUTTONS: &[Button] = &[("quest_accept", AcceptAs("monk_chaos_q10559_04.htm"))];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (MONK_OF_CHAOS, Created, "monk_chaos_q10559_01.htm"),
    (MONK_OF_CHAOS, Started, "monk_chaos_q10559_05.htm"),
    (ANY, Created, "herphah_q10559_01.htm"),
    (ANY, Started, "herphah_q10559_02.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10559BeforeTheGuide;

impl QuestScript for Q10559BeforeTheGuide {
    fn id(&self) -> i32 {
        10559
    }

    fn name(&self) -> &'static str {
        "Q10559_BeforeTheGuide"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10559_BeforeTheGuide"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS, HERPHAH]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS, HERPHAH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed("Q10556_ForgottenPowerStartOfFate")
            && !ctx.other_quest_completed("Q10557_NewPowerWindsOfFate"))
        .then(|| "monk_chaos_q10559_02.htm".to_string())
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        match (ctx.npc_id, reply) {
            (MONK_OF_CHAOS, 1) => ctx.show_html_file("monk_chaos_q10559_03.htm"),
            (MONK_OF_CHAOS, 2) if ctx.is_started() => ctx.teleport_to(146_516, 26833, -2200),
            (HERPHAH, 10) if ctx.is_started() => {
                ctx.exit_quest(false, true);
                ctx.tutorial_show_id(25);
                ctx.give_items(BALTHUS_KNIGHT_BRACLET, 1);
                ctx.show_html_file("herphah_q10559_03.htm");
            }
            _ => {}
        }
    }
}
