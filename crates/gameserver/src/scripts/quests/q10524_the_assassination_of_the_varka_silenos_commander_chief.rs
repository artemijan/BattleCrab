//! The Assassination of the Varka Silenos Commander Chief (10524) — port of
//! `dist/game/data/scripts/quests/Q10524_TheAssassinationOfTheVarkaSilenosCommanderChief/`:
//! after 10523, Hansen sends an Ertheia fighter of 76–80 after Chief Horus,
//! who calls Kampf, Sakum's clone, to avenge him as he falls. F176: the
//! start button checks nothing; the port checks race, class group, level
//! and 10523.

use crate::scripts::ertheia_assassination::{Avenger, ErtheiaAssassination};

pub const QUEST_NAME: &str = "Q10524_TheAssassinationOfTheVarkaSilenosCommanderChief";

const HANSEN: i32 = 33853;
const CHIEF_HORUS: i32 = 27503;
const KAMPF: i32 = 27516;
const COME_KAMPF_PROTECT_ME: i32 = 1_802_369;
const CLASS_GROUP: &str = "FIGHTER_GROUP";
// The refusals: not Ertheia; not of the class group; level or 10523.
const NOT_ERTHEIA: &str = "33853-00.html";
const WRONG_CLASS: &str = "33853-00a.htm";
const NOT_YET: &str = "33853-00.html";

pub(in crate::scripts) const QUEST: ErtheiaAssassination = ErtheiaAssassination {
    id: 10524,
    name: QUEST_NAME,
    html_dir: "quests/Q10524_TheAssassinationOfTheVarkaSilenosCommanderChief",
    npc: HANSEN,
    target: CHIEF_HORUS,
    class_group: CLASS_GROUP,
    not_ertheia: NOT_ERTHEIA,
    wrong_class: WRONG_CLASS,
    not_yet: NOT_YET,
    previous:
        crate::scripts::quests::q10523_the_assassination_of_the_varka_silenos_commander::QUEST_NAME,
    reward_exp: 351_479_151,
    avenger: Some(Avenger {
        npc: KAMPF,
        call: COME_KAMPF_PROTECT_ME,
    }),
};
