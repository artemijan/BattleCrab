//! The Dark Secret of the Ketra Orcs (10526) — port of
//! `dist/game/data/scripts/quests/Q10526_TheDarkSecretOfTheKetraOrcs/`:
//! after Navari's letter, Lugonnes has an Ertheia mage of 76–80 kill a
//! hundred each of Embryo's backup shooters and wizards at the Ketra Orc
//! Outpost. Every Ketra orc killed calls one up to avenge it, a wizard for
//! the casters and a shooter for the rest, and they keep coming after the
//! count is full. F176: the start button checks nothing; the port checks
//! race, class group and level.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Category, Levels, Race},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, NeedLevel},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::embryo_avengers::DarkSecret;

pub const QUEST_NAME: &str = "Q10526_TheDarkSecretOfTheKetraOrcs";

const LUGONNES: i32 = 33852;
const BACKUP_SHOOTER: i32 = 27511;
const BACKUP_WIZARD: i32 = 27512;
/// The ones that call up a backup shooter.
const SOLDIERS: [i32; 9] = [
    21335, // Ketra Orc Elite Soldier
    21336, // Ketra Orc Centurion
    21332, // Ketra Orc Lieutenant
    21327, // Ketra Orc Raider
    21328, // Ketra Orc Scout
    21339, // Ketra Orc Officer
    21340, // Ketra Orc Battalion Commander
    21346, // Ketra Orc Head Royal Guard
    21331, // Ketra Orc Warrior
];
/// The ones that call up a backup wizard.
const CASTERS: [i32; 5] = [
    21347, // Ketra's Prophet
    21342, // Ketra Orc Grand Priest
    21329, // Ketra Orc Shaman
    21345, // Ketra's Head Shaman
    21334, // Ketra Orc Medium
];
const KILL_NPCS: [i32; 16] = [
    BACKUP_SHOOTER,
    BACKUP_WIZARD,
    21335,
    21336,
    21332,
    21327,
    21328,
    21339,
    21340,
    21346,
    21331,
    21347,
    21342,
    21329,
    21345,
    21334,
];
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
const SECRET: DarkSecret = DarkSecret {
    backup_shooter: BACKUP_SHOOTER,
    backup_wizard: BACKUP_WIZARD,
    soldiers: &SOLDIERS,
    casters: &CASTERS,
};

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33852-00a.html"),
    (Category("MAGE_GROUP"), "33852-00.htm"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33852-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33852-02.htm", Show),
    ("33852-03.htm", Show),
    ("33852-04.htm", Accept),
    (
        "33852-07.html",
        Do(2, &[NeedLevel(MIN_LEVEL), ExpSp(492_760_460, 5519), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33852-01.htm"),
    (ANY, At(1), "33852-05.html"),
    (ANY, At(2), "33852-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10526TheDarkSecretOfTheKetraOrcs;

impl QuestScript for Q10526TheDarkSecretOfTheKetraOrcs {
    fn id(&self) -> i32 {
        10526
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10526_TheDarkSecretOfTheKetraOrcs"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUGONNES]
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        SECRET.on_kill(ctx);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        SECRET.npc_log_list(ctx)
    }
}
