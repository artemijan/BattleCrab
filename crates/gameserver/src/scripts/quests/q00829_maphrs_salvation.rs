//! Maphrs Salvation (829) — port of
//! `dist/game/data/scripts/quests/Q00829_MaphrsSalvation/`: A crate of the
//! goods sent to Gludin, found for Blacksmith Kluto, daily, from 100. F176 on
//! the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FinishDaily, GiveRated},
    TalkPage,
    When::{Completed, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const BLACKSMITH_KLUTO: i32 = 34098;
const BLACKSMITH_KLUTO_FINISH: i32 = 34153;
const TRANSPORT_GOODS_NPC: i32 = 34102;
const TRASPORT_GOODS_ITEM: i32 = 46373;
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34098-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34098-02.htm", Show),
    ("34098-03.htm", Show),
    ("34098-04.html", Accept),
    (
        "34153-02.html",
        Do(
            2,
            &[
                GiveRated(GLUDIN_HERO_REWARD, 1),
                ExpSp(2_175_228_000, 5_220_534),
                FinishDaily,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    // Java: the finished-for-today page at either NPC, the new day's
    // offer only at the start NPC.
    // Java: the field NPC asks for the report at any step; its button
    // pays at cond 2 only.
    (BLACKSMITH_KLUTO, DoneToday, "34098-06.html"),
    (BLACKSMITH_KLUTO, Created, "34098-01.htm"),
    (BLACKSMITH_KLUTO, Started, "34098-05.html"),
    (BLACKSMITH_KLUTO_FINISH, Started, "34153-01.html"),
    (BLACKSMITH_KLUTO_FINISH, Completed, "34098-06.html"),
];

pub struct Q00829MaphrsSalvation;

impl QuestScript for Q00829MaphrsSalvation {
    fn id(&self) -> i32 {
        829
    }

    fn name(&self) -> &'static str {
        "Q00829_MaphrsSalvation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00829_MaphrsSalvation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BLACKSMITH_KLUTO]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BLACKSMITH_KLUTO, BLACKSMITH_KLUTO_FINISH]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[TRANSPORT_GOODS_NPC]
    }

    fn quest_items(&self) -> &[i32] {
        &[TRASPORT_GOODS_ITEM]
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

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return None;
        }
        let finder = ctx.player;
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.give_items(TRASPORT_GOODS_ITEM, 1);
                ctx.set_cond(2, true);
            }
        }
        ctx.retarget(finder);
        ctx.delete_npc();
        Some("34102-01.html".to_string())
    }
}
