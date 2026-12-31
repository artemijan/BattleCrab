//! Mutual Benefit (10394) — port of
//! `dist/game/data/scripts/quests/Q10394_MutualBenefit/`: Kelios wants
//! fifteen Hunter Gargoyles and twenty each of Tarlk and Elder Tarlk
//! Basilisks.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10394_MutualBenefit";

const KELIOS: i32 = 33862;
const GARGOYLE: i32 = 20241; // Hunter Gargoyle
const BASILISK: i32 = 20573; // Tarlk Basilisk
const ELDER_BASILISK: i32 = 20574; // Elder Tarlk Basilisk
/// Each hunt and its count.
const HUNTS: [(i32, i32); 3] = [(GARGOYLE, 15), (BASILISK, 20), (ELDER_BASILISK, 20)];

const MIN_LEVEL: i32 = 46;
const MAX_LEVEL: i32 = 52;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33862-09.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33862-08.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33862-02.htm", Show),
    ("33862-03.htm", Show),
    ("33862-04.htm", Accept),
    (
        "33862-07.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 6758129, 756)],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33862-01.htm"),
    (ANY, At(1), "33862-05.html"),
    (ANY, At(2), "33862-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10394MutualBenefit;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10394MutualBenefit {
    fn id(&self) -> i32 {
        10394
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10394_MutualBenefit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KELIOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KELIOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[GARGOYLE, BASILISK, ELDER_BASILISK]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if let Some(&(npc, cap)) = HUNTS.iter().find(|(id, _)| *id == ctx.npc_id) {
            let n = ctx.get_int(&killed(npc));
            if n < cap {
                ctx.set_var(&killed(npc), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
        if HUNTS
            .iter()
            .all(|&(npc, cap)| ctx.get_int(&killed(npc)) == cap)
        {
            ctx.set_cond(2, true);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        HUNTS
            .iter()
            .map(|&(npc, _)| (npc, false, ctx.get_int(&killed(npc))))
            .collect()
    }
}
