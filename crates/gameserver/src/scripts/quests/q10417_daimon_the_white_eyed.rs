//! Daimon the White-Eyed (10417) — port of
//! `dist/game/data/scripts/quests/Q10417_DaimonTheWhiteEyed/`: after 10416,
//! the Eye of Argos sends a non-Ertheia player to kill Daimon the White-Eyed,
//! then back to Janitt with its message. F176: the start button checks
//! nothing; the port checks race, level and 10416. F195: the reward paid
//! exp only above level 70, so a level 70 player, inside the quest's own
//! 70–75 range, got none; the port pays from 70.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, SetCond, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10417_DaimonTheWhiteEyed";

// NPCs
const EYE_OF_ARGOS: i32 = 31683;
const JANITT: i32 = 33851;
const DAIMON_THE_WHITE_EYED: i32 = 27499;
const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 75;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "31683-09.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "31683-08.htm"),
    (
        Finished(super::q10416_in_search_of_the_eye_of_argos::QUEST_NAME),
        "31683-08.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31683-02.htm", Show),
    ("31683-03.htm", Show),
    ("31683-04.htm", Accept),
    ("31683-07.html", Do(2, &[SetCond(3)])),
    (
        "31683-03.html",
        Do(
            3,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 306_167_814, 3265)],
        ),
    ),
];

pub struct Q10417DaimonTheWhiteEyed;

impl QuestScript for Q10417DaimonTheWhiteEyed {
    fn id(&self) -> i32 {
        10417
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10417_DaimonTheWhiteEyed"
    }
    fn start_npcs(&self) -> &[i32] {
        &[EYE_OF_ARGOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[EYE_OF_ARGOS, JANITT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DAIMON_THE_WHITE_EYED]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let eye = ctx.npc_id == EYE_OF_ARGOS;
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if eye {
                html = "31683-01.htm".to_string();
            }
        } else if ctx.is_started() {
            let page = match (ctx.cond(), eye) {
                (1, true) => "31683-05.html",
                (2, true) => "31683-06.html",
                (3, true) => "31683-07.html",
                (1 | 2, false) => "33851-01.html",
                (3, false) => "33851-02.html",
                _ => return Some(html),
            };
            html = page.to_string();
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance(ctx, 1);
    }
}
