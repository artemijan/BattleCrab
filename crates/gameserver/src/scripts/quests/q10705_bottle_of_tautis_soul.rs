use crate::scripts::quests::bottle_of_soul::BottleOfSoul;
use crate::scripts::quests::q10384_an_audience_with_tauti::QUEST_NAME as AN_AUDIENCE_WITH_TAUTI;

const FERGASON: i32 = 33681;
const BOTTLE_OF_TAUTIS_SOUL: i32 = 35295;
const MIN_LEVEL: i32 = 97;

pub(in crate::scripts) const QUEST: BottleOfSoul = BottleOfSoul {
    id: 10705,
    name: "Q10705_BottleOfTautisSoul",
    html_dir: "quests/Q10705_BottleOfTautisSoul",
    npc: FERGASON,
    bottle: BOTTLE_OF_TAUTIS_SOUL,
    min_level: MIN_LEVEL,
    boss_quest: AN_AUDIENCE_WITH_TAUTI,
    marks_boss_quest: true,
};
