//! An Audience with Tauti (10384) — port of
//! `dist/game/data/scripts/quests/Q10384_AnAudienceWithTauti/`: a fragment of
//! the extreme Tauti for Fergason. F176 on the start button. F226: it paid at
//! any step, Aku's button set it back, and only the killer got a fragment.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{Between, Completed, Created, HoldingAt, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10383_fergasons_offer;

pub const QUEST_NAME: &str = "Q10384_AnAudienceWithTauti";

const FERGASON: i32 = 33681;
const AKU: i32 = 33671;
const TAUTI: i32 = 29237;
const TAUTIS_FRAGMENT: i32 = 34960;
const BOTTLE_OF_TAUTIS_SOUL: i32 = 35295;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "maestro_ferguson_q10384_05.html"),
    (
        Finished(q10383_fergasons_offer::QUEST_NAME),
        "maestro_ferguson_q10384_06.html",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (FERGASON, Created, "maestro_ferguson_q10384_01.htm"),
    (
        FERGASON,
        HoldingAt(3, TAUTIS_FRAGMENT, 1),
        "maestro_ferguson_q10384_09.html",
    ),
    (FERGASON, Between(1, 2), "maestro_ferguson_q10384_08.html"),
    (FERGASON, Completed, "maestro_ferguson_q10384_07.html"),
    (AKU, Started, "sofa_aku_q10384_01.html"),
];

pub struct Q10384AnAudienceWithTauti;

impl QuestScript for Q10384AnAudienceWithTauti {
    fn id(&self) -> i32 {
        10384
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10384_AnAudienceWithTauti"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FERGASON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FERGASON, AKU]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TAUTI]
    }
    fn quest_items(&self) -> &[i32] {
        &[TAUTIS_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "maestro_ferguson_q10384_02.htm"
            | "maestro_ferguson_q10384_03.htm"
            | "maestro_ferguson_q10384_10.html" => {}
            "maestro_ferguson_q10384_04.html" => {
                ctx.accept_quest()?;
            }
            "sofa_aku_q10384_02.html" if ctx.is_started() => {
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
            }
            "maestro_ferguson_q10384_11.html" if ctx.is_cond(3) => {
                // 10705 gives the quest again for the bottle alone.
                if ctx.memo_state() < 1 {
                    ctx.add_exp_and_sp(951_127_800, 435_041_400);
                    ctx.give_adena(3_256_740, true);
                }
                ctx.give_items(BOTTLE_OF_TAUTIS_SOUL, 1);
                ctx.exit_quest(false, true);
            }
            // Java's page is the no-quest one unless an event names another.
            _ => return Some(ctx.no_quest_html()),
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, true) {
            ctx.retarget(member);
            if ctx.is_cond(2) && ctx.in_range_of_npc(member, range, true) {
                ctx.set_cond(3, true);
                ctx.give_items(TAUTIS_FRAGMENT, 1);
            }
        }
    }
}
