//! Quieting the Storm (10757) — port of
//! `dist/game/data/scripts/quests/Q10757_QuietingTheStorm/`: Pio wants five
//! Wind Vortexes and one Giant or Immense Windima.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::talk;
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;

pub const QUEST_NAME: &str = "Q10757_QuietingTheStorm";

// NPC
const PIO: i32 = 33963;
// Monsters
const VORTEX: i32 = 23417;
const GIANT_WINDIMA: i32 = 23419;
const IMMENSE_WINDIMA: i32 = 23420;

const MIN_LEVEL: i32 = 24;
const VORTEX_COUNT_VAR: &str = "VortexKillCount";
const WINDIMA_COUNT_VAR: &str = "WindimaKillCount";
const IMMENSE_WINDIMA_OR_GIANT_WINDIMA: i32 = 575_711;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33963-00.htm"),
    (MinLevel(MIN_LEVEL), "33963-00.htm"),
    (
        Finished(super::q10756_an_interdimensional_draft::QUEST_NAME),
        "33963-00.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33963-01.htm", Show),
    ("33963-02.htm", Show),
    ("33963-03.htm", Show),
    ("33963-04.htm", Show),
    ("33963-05.htm", Accept),
    (
        "33963-08.html",
        ShowAndDo(2, &[StoryReward, ExpSp(808_754, 151), Finish]),
    ),
];

pub struct Q10757QuietingTheStorm;

impl QuestScript for Q10757QuietingTheStorm {
    fn id(&self) -> i32 {
        10757
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10757_QuietingTheStorm"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[VORTEX, GIANT_WINDIMA, IMMENSE_WINDIMA]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    /// Any Windima after the first only re-sets the count to 1.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let mut vortex = ctx.get_int(VORTEX_COUNT_VAR);
        let mut windima = ctx.get_int(WINDIMA_COUNT_VAR);
        if ctx.npc_id == VORTEX {
            if vortex < 5 {
                vortex += 1;
                ctx.set_var(VORTEX_COUNT_VAR, vortex.to_string());
            }
        } else if windima != 1 {
            windima += 1;
            ctx.set_var(WINDIMA_COUNT_VAR, windima.to_string());
        }
        if vortex >= 5 && windima >= 1 {
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33963-01.htm", "33963-06.html", "33963-07.html")
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let mut log = Vec::new();
        if ctx.is_cond(1) {
            let vortex = ctx.get_int(VORTEX_COUNT_VAR);
            if vortex > 0 {
                log.push((VORTEX, false, vortex));
            }
            if ctx.get_int(WINDIMA_COUNT_VAR) == 1 {
                log.push((IMMENSE_WINDIMA_OR_GIANT_WINDIMA, true, 1));
            }
        }
        log
    }
}
