//! An Ominous Request (762) — port of
//! `dist/game/data/scripts/quests/Q00762_AnOminousRequest/`: the Mysterious
//! Wizard's daily for non-Ertheia mages at 65–70 in the Forest of the Dead.
//! Fifty Monster Bones open the hand-in, and every Monster Blood gathered
//! after them raises the pay. F176: the start button checks nothing; the
//! port checks race, level and class group. F196: Java lists the Requiem
//! Priest twice, so each one killed rolled the drop twice; the port lists it
//! once. Round 22: the offer after the daily reset checks the start
//! conditions.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Category, Levels, NotRace},
    DONE_FOR_TODAY,
    Press::{Accept, Do, Show},
    StartRule,
    Step::Run,
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::mercenary_daily::{self, MIN_LEVEL};

pub const QUEST_NAME: &str = "Q00762_AnOminousRequest";

const MYSTERIOUS_WIZARD: i32 = 31522;
const MONSTERS: [i32; 38] = [
    21547, // Corrupted Knight
    21551, // Resurrected Royal Guard
    21553, // Trampled Man
    21557, // Bone Snatcher
    21559, // Bone Maker
    21561, // Sacrificed Man
    21563, // Bone Collector
    21565, // Bone Animator
    21567, // Bone Slayer
    21570, // Ghost of Betrayer
    21572, // Bone Sweeper
    21574, // Bone Grinder
    21578, // Behemoth Zombie
    21580, // Bone Caster
    21581, // Bone Puppeteer
    21583, // Bone Scavenger
    21587, // Vampire Warrior
    21590, // Vampire Magister
    21593, // Vampire Warlord
    21596, // Requiem Lord
    21599, // Requiem Priest
    21549, // Corrupted Royal Guard
    21555, // Slaughter Executioner
    21560, // Bone Shaper
    21562, // Guillotine's Ghost
    21564, // Skull Collector
    21566, // Skull Animator
    21568, // Devil Bat
    21571, // Ghost of Rebel Soldier
    21573, // Atrox
    21576, // Ghost of Guillotine
    21579, // Ghost of Rebel Leader
    21582, // Vampire Soldier
    21585, // Vampire Magician
    21586, // Vampire Adept
    21588, // Vampire Wizard
    21591, // Vampire Magister
    21595, // Vampire Warlord
];
// Items
const BONE: i32 = 36670; // Monster Bone
const BLOOD: i32 = 36671; // Monster Blood
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "MAGE_GROUP";

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "31522-10.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "31522-11.htm"),
    (Category(CLASS_GROUP), "31522-11.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    // Java offers `01` straight after the reset, past the start
    // conditions (race, level band, mage group) the dispatcher reads
    // for every other new quest; the port reads them here too, as
    // round 7 did for 764.
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "31522-01.htm"),
    (ANY, At(1), "31522-05.html"),
    (ANY, Started, "31522-06.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31522-02.htm", Show),
    ("31522-03.htm", Show),
    ("31522-07.html", Show),
    ("31522-08.html", Show),
    ("31522-04.htm", Accept),
    (
        "31522-09.html",
        Do(2, &[Run(|ctx| mercenary_daily::pay(ctx, BLOOD))]),
    ),
];

pub struct Q00762AnOminousRequest;

impl QuestScript for Q00762AnOminousRequest {
    fn id(&self) -> i32 {
        762
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00762_AnOminousRequest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_WIZARD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_WIZARD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BONE, BLOOD]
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
        mercenary_daily::gather(ctx, BONE, BLOOD);
    }
}
