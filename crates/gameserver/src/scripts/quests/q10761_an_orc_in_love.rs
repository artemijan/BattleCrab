//! An Orc in Love (10761) — port of
//! `dist/game/data/scripts/quests/Q10761_AnOrcInLove/`: Vorbos wants thirty
//! Turek Orcs dead.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{MinLevel, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10761_AnOrcInLove";

// NPC
const VORBOS: i32 = 33966;
// Monsters
const MONSTERS: [i32; 9] = [
    20494, // Turek War Hound
    20495, // Turek Orc Prefect
    20496, // Turek Orc Archer
    20497, // Turek Orc Skirmisher
    20498, // Turek Orc Supplier
    20499, // Turek Orc Footman
    20500, // Turek Orc Sentinel
    20501, // Turek Orc Priest
    20546, // Turek Orc Elder
];

const MIN_LEVEL: i32 = 30;
const KILL_COUNT_VAR: &str = "KillCount";
const KILL_TUREK_ORCS: (i32, bool) = (576111, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33966-00.htm"),
    (MinLevel(MIN_LEVEL), "33966-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33966-02.htm", Show),
    ("33966-03.htm", Show),
    ("33966-04.htm", Show),
    ("33966-05.htm", Accept),
    (
        "33966-08.html",
        ShowAndDo(2, &[StoryReward, ExpSp(706841, 85), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33966-01.htm"),
    (ANY, At(1), "33966-06.html"),
    (ANY, Started, "33966-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10761AnOrcInLove;

impl QuestScript for Q10761AnOrcInLove {
    fn id(&self) -> i32 {
        10761
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10761_AnOrcInLove"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.play_sound(quest_sounds::ITEMGET);
        let kills = ctx.get_int(KILL_COUNT_VAR);
        if kills < 30 {
            ctx.set_var(KILL_COUNT_VAR, (kills + 1).to_string());
            if kills + 1 >= 30 {
                ctx.set_cond(2, true);
            }
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, KILL_TUREK_ORCS, KILL_COUNT_VAR)
    }
}
