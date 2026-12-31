//! Embryo in the Swamp of Screams (10410) — port of
//! `dist/game/data/scripts/quests/Q10410_EmbryoInTheSwampOfScreams/`: after 10409, Dokara wants
//! three hundred embryos killed; every stakato monster a player on the quest
//! kills calls one up to avenge it. F176: the start button checks nothing;
//! the port checks race, class group, level and 10409.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Category, Finished, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::embryo_avengers::EmbryoHunt;
use crate::scripts::quest_kinds::talk;

pub const QUEST_NAME: &str = "Q10410_EmbryoInTheSwampOfScreams";

const DOKARA: i32 = 33847;
const EMBRYO: i32 = 27508;
const MONSTERS: [i32; 10] = [
    21508, // Splinter Stakato
    21509, // Splinter Stakato Worker
    21510, // Splinter Stakato Soldier
    21511, // Splinter Stakato Drone
    21513, // Needle Stakato
    21514, // Needle Stakato Worker
    21515, // Needle Stakato Soldier
    21516, // Needle Stakato Drone
    21517, // Needle Stakato Drone
    21518, // Frenzied Stakato Soldier
];
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const HUNT: EmbryoHunt = EmbryoHunt { embryo: EMBRYO };
/// The kill list: the zone's monsters and the embryo.
const KILL_NPCS: [i32; 11] = {
    let mut ids = [EMBRYO; 11];
    let mut i = 0;
    while i < 10 {
        ids[i] = MONSTERS[i];
        i += 1;
    }
    ids
};

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33847-09.html"),
    (Category("FIGHTER_GROUP"), "33847-08.htm"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33847-08.htm"),
    (
        Finished(super::q10409_a_suspicious_vagabond_in_the_swamp::QUEST_NAME),
        "33847-08.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33847-02.htm", Show),
    ("33847-03.htm", Show),
    ("33847-04.htm", Accept),
    (
        "33847-07.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 161_046_201, 4072)],
        ),
    ),
];

pub struct Q10410EmbryoInTheSwampOfScreams;

impl QuestScript for Q10410EmbryoInTheSwampOfScreams {
    fn id(&self) -> i32 {
        10410
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10410_EmbryoInTheSwampOfScreams"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33847-01.htm", "33847-05.html", "33847-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        HUNT.on_kill(ctx);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        HUNT.npc_log_list(ctx)
    }
}
