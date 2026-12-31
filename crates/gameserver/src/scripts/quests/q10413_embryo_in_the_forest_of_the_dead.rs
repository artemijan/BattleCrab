//! Embryo in the Forest of the Dead (10413) — port of
//! `dist/game/data/scripts/quests/Q10413_EmbryoInTheForestOfTheDead/`: after 10412, Hatuba wants
//! three hundred embryos killed; every Forest of the Dead monster a player on the quest
//! kills calls one up to avenge it. F176: the start button checks nothing;
//! the port checks race, class group, level and 10412.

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

pub const QUEST_NAME: &str = "Q10413_EmbryoInTheForestOfTheDead";

const HATUBA: i32 = 33849;
const EMBRYO: i32 = 27509;
const MONSTERS: [i32; 38] = [
    21547, 21551, 21553, 21557, 21559, 21561, 21563, 21565, 21567, 21570, 21572, 21574, 21578,
    21580, 21581, 21583, 21587, 21590, 21593, 21596, 21599, 21549, 21555, 21560, 21562, 21564,
    21566, 21568, 21571, 21573, 21576, 21579, 21582, 21585, 21586, 21588, 21591, 21595,
];
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const HUNT: EmbryoHunt = EmbryoHunt { embryo: EMBRYO };
/// The kill list: the zone's monsters and the embryo.
const KILL_NPCS: [i32; 39] = {
    let mut ids = [EMBRYO; 39];
    let mut i = 0;
    while i < 38 {
        ids[i] = MONSTERS[i];
        i += 1;
    }
    ids
};

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33849-08.html"),
    (Category("MAGE_GROUP"), "33849-09.htm"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33849-09.htm"),
    (
        Finished(super::q10412_a_suspicious_vagabond_in_the_forest::QUEST_NAME),
        "33849-09.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33849-02.htm", Show),
    ("33849-03.htm", Show),
    ("33849-04.htm", Accept),
    (
        "33849-07.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 161_046_201, 4072)],
        ),
    ),
];

pub struct Q10413EmbryoInTheForestOfTheDead;

impl QuestScript for Q10413EmbryoInTheForestOfTheDead {
    fn id(&self) -> i32 {
        10413
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10413_EmbryoInTheForestOfTheDead"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA]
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
        talk::by_cond(ctx, "33849-01.htm", "33849-05.html", "33849-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        HUNT.on_kill(ctx);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        HUNT.npc_log_list(ctx)
    }
}
