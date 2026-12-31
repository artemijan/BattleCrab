//! Assassination of the Ketra Orc Chief (10427) — port of
//! `dist/game/data/scripts/quests/Q10427_AssassinationOfTheKetraOrcChief/`:
//! after 10426, Lugonnes sends a non-Ertheia wizard of 76–80 after Chief
//! Brakki; Kampf, Sakum's clone, shows up for a minute when the chief falls,
//! and the pay is fifteen of the attribute stone of the player's choice.
//! F176: the start button checks nothing; the port checks race, class
//! group, level and 10426. F198: a player who had not finished 10426 was
//! turned away with `33853-09.htm`, Hansen's page, which is not in this
//! quest's folder, so the dialog went blank; the port shows `33852-09.htm`.

use crate::game_loop::quests::tables::NO_QUEST;
use crate::scripts::camp_assassination::CampAssassination;

pub const QUEST_NAME: &str = "Q10427_AssassinationOfTheKetraOrcChief";

const LUGONNES: i32 = 33852;
const CHIEF_BRAKKI: i32 = 27501;
const KAMPF_AT: (i32, i32, i32, i32) = (142_130, -82520, -6487, 0);

pub(in crate::scripts) const QUEST: CampAssassination = CampAssassination {
    id: 10427,
    name: QUEST_NAME,
    html_dir: "quests/Q10427_AssassinationOfTheKetraOrcChief",
    npc: LUGONNES,
    target: CHIEF_BRAKKI,
    kampf_at: Some(KAMPF_AT),
    story: ["02.htm", "04.html"],
    accept: "03.htm",
    finished: NO_QUEST,
    class_group: "WIZARD_GROUP",
    max_level: Some(80),
    previous: crate::scripts::quests::q10426_assassination_of_the_ketra_orc_commander::QUEST_NAME,
    reward_exp: 327_446_943,
};
