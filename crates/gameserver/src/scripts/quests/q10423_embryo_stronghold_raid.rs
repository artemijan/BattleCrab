//! Embryo Stronghold Raid (10423) — port of
//! `dist/game/data/scripts/quests/Q10423_EmbryoStrongholdRaid/`: thirty
//! officers of the Embryo in their stronghold for Erda, once, from 100. F176
//! on the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;

const ERDA: i32 = 34319;
const MOBS: [i32; 31] = [
    26199, 26200, 26201, 26202, 26203, 26204, 26205, 26206, 26207, 26208, 26209, 26210, 26211,
    26212, 26213, 26214, 26215, 26216, 26217, 26218, 26219, 26220, 26221, 26222, 26223, 26224,
    26225, 26226, 26227, 26228, 26229,
];
const SUPERIOR_GIANTS_CODEX: i32 = 46151;
const MIN_LEVEL: i32 = 100;
const DEFEAT_EMBRYO_OFFICER: i32 = 542_305;

const KILLED: &str = "killed_26199";

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34319-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34319-02.htm", Show),
    ("34319-03.htm", Show),
    ("34319-07.html", Show),
    ("34319-04.htm", Accept),
    (
        "34319-08.html",
        Do(
            2,
            &[
                Give(SUPERIOR_GIANTS_CODEX, 1),
                ExpSp(29_682_570_651, 71_108_570),
                Finish,
            ],
        ),
    ),
];

pub struct Q10423EmbryoStrongholdRaid;

impl QuestScript for Q10423EmbryoStrongholdRaid {
    fn id(&self) -> i32 {
        10423
    }

    fn name(&self) -> &'static str {
        "Q10423_EmbryoStrongholdRaid"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10423_EmbryoStrongholdRaid"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond_else_no_quest(ctx, "34319-01.htm", "34319-05.html", "34319-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::count_each(ctx, 1, KILLED, 30);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (DEFEAT_EMBRYO_OFFICER, true), KILLED)
    }
}
