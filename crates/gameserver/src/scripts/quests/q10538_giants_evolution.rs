//! Giants Evolution (10538) — port of
//! `dist/game/data/scripts/quests/Q10538_GiantsEvolution/`: a hundred traces
//! from the giants' roots and essences for Retbach, whose shine energy raises
//! some of them, once, from 100 with the Giant Trackers' trust. F176 on the
//! start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, NeedLevel},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10537_kamael_disarray::raise_giant;
use data::enums::Faction;

const RETBACH: i32 = 34218;
const ESSENCE_LASSER_GIANTS: i32 = 23754;
const ROOT_LASSER_GIANTS: i32 = 23749;
const DEMON_TRACE: i32 = 46755;
const GINATS_ENERGY: i32 = 35563;
const MIN_LEVEL: i32 = 100;

/// Who may take the quest.
const START: &[StartRule] = &[
    (FactionLevel(Faction::GiantTrackers, 2), "34218-00.htm"),
    (MinLevel(MIN_LEVEL), "34218-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34218-02.htm", Show),
    ("34218-03.htm", Show),
    ("34218-04.htm", Accept),
    (
        "34218-06.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                ExpSp(16_610_832_000, 39_865_770),
                Give(GINATS_ENERGY, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34218-01.htm"),
    (ANY, At(1), "34218-04.htm"),
    (ANY, Started, "34218-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10538GiantsEvolution;

impl QuestScript for Q10538GiantsEvolution {
    fn id(&self) -> i32 {
        10538
    }

    fn name(&self) -> &'static str {
        "Q10538_GiantsEvolution"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10538_GiantsEvolution"
    }

    fn start_npcs(&self) -> &[i32] {
        &[RETBACH]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RETBACH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ESSENCE_LASSER_GIANTS, ROOT_LASSER_GIANTS]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[ESSENCE_LASSER_GIANTS, ROOT_LASSER_GIANTS]
    }

    fn quest_items(&self) -> &[i32] {
        &[DEMON_TRACE]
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
        kills::collect_without_npc(ctx, 1, (DEMON_TRACE, 100, 1.0), true);
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _skill_level: i32, _targets: &[i32]) {
        raise_giant(ctx, skill_id, 1);
    }
}
