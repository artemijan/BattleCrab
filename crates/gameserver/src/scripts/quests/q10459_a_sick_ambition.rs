//! A Sick Ambition (10459) — port of
//! `dist/game/data/scripts/quests/Q10459_ASickAmbition/`: Beleth, or his
//! right-hand Darion, for Leona Blackbird, from 99 after "Elikia's Letter".
//! F176 on the start button. F232: the quest could not be finished, for the
//! Leona who pays (33899) stands nowhere; the one in the camp pays too. And
//! only the killer's party counted, though Beleth takes 49 players.

use crate::game_loop::npc::bosses::grand_boss::BELETH;
use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10455_elikias_letter;

const LEONA_BLACKBIRD: i32 = 31595;
const LEONA_IN_THE_FIELD: i32 = 33899;
const DARION: i32 = 25603;
const SP_RUNE_PACK: i32 = 37903;
const MIN_LEVEL: i32 = 99;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31595-00.htm"),
    (Finished(q10455_elikias_letter::QUEST_NAME), "31595-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31595-02.htm", Show),
    ("31595-03.htm", Show),
    ("31595-04.htm", Accept),
    (
        "33899-02.html",
        Do(
            2,
            &[Give(SP_RUNE_PACK, 1), ExpSp(555_716_700, 2_133_952), Finish],
        ),
    ),
];

pub struct Q10459ASickAmbition;

impl QuestScript for Q10459ASickAmbition {
    fn id(&self) -> i32 {
        10459
    }
    fn name(&self) -> &'static str {
        "Q10459_ASickAmbition"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10459_ASickAmbition"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD, LEONA_IN_THE_FIELD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DARION, BELETH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = if ctx.is_created() {
            if ctx.npc_id != LEONA_BLACKBIRD {
                return Some(ctx.no_quest_html());
            }
            "31595-01.htm"
        } else if ctx.is_cond(2) {
            "33899-01.html"
        } else if ctx.npc_id == LEONA_BLACKBIRD {
            "31595-05.html"
        } else {
            "33899-03.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_within_reach(ctx, true);
    }
}
