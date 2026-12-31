//! The Dark Secret of Varka Silenos (10522) — port of
//! `dist/game/data/scripts/quests/Q10522_TheDarkSecretOfVarkaSilenos/`: after
//! Navari's letter, Hansen has an Ertheia fighter of 76–80 kill a hundred
//! each of Embryo's backup shooters and wizards at the Varka Silenos
//! Barracks. Every Varka killed calls one up to avenge it, a wizard for the
//! casters and a shooter for the rest, and they keep coming after the count
//! is full. F176: the start button checks nothing; the port checks race,
//! class group and level.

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

pub const QUEST_NAME: &str = "Q10522_TheDarkSecretOfVarkaSilenos";

const HANSEN: i32 = 33853;
const BACKUP_SHOOTER: i32 = 27514;
const BACKUP_WIZARD: i32 = 27515;
/// The ones that call up a backup shooter.
const SOLDIERS: [i32; 7] = [
    21350, // Varka Silenos Recruit
    21351, // Varka Silenos Footman
    21353, // Varka Silenos Scout
    21354, // Varka Silenos Hunter
    21369, // Varka's Commander
    21370, // Varka's Elite Escort
    21358, // Varka Silenos Warrior
];
/// The ones that call up a backup wizard.
const CASTERS: [i32; 2] = [
    21357, // Varka Silenos Shaman
    21355, // Varka Silenos Priest
];
const KILL_NPCS: [i32; 11] = [
    BACKUP_SHOOTER,
    BACKUP_WIZARD,
    21350,
    21351,
    21353,
    21354,
    21369,
    21370,
    21358,
    21357,
    21355,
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
    (Race(ERTHEIA), "33853-00a.html"),
    (Category("FIGHTER_GROUP"), "33853-00a.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33853-00.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33853-02.htm", Show),
    ("33853-03.htm", Show),
    ("33853-04.htm", Accept),
    (
        "33853-07.html",
        Do(2, &[NeedLevel(MIN_LEVEL), ExpSp(492_760_460, 5519), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33853-01.htm"),
    (ANY, At(1), "33853-05.html"),
    (ANY, At(2), "33853-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10522TheDarkSecretOfVarkaSilenos;

impl QuestScript for Q10522TheDarkSecretOfVarkaSilenos {
    fn id(&self) -> i32 {
        10522
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10522_TheDarkSecretOfVarkaSilenos"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HANSEN]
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
