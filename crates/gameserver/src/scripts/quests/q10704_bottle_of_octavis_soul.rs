use crate::scripts::quests::bottle_of_soul::BottleOfSoul;
use crate::scripts::quests::q10354_resurrected_owner_of_hall::QUEST_NAME as RESURRECTED_OWNER_OF_HALL;

const LYDIA: i32 = 32892;
const BOTTLE_OF_OCTAVIS_SOUL: i32 = 34884;
const MIN_LEVEL: i32 = 95;

pub(in crate::scripts) const QUEST: BottleOfSoul = BottleOfSoul {
    id: 10704,
    name: "Q10704_BottleOfOctavisSoul",
    html_dir: "quests/Q10704_BottleOfOctavisSoul",
    npc: LYDIA,
    bottle: BOTTLE_OF_OCTAVIS_SOUL,
    min_level: MIN_LEVEL,
    boss_quest: RESURRECTED_OWNER_OF_HALL,
    marks_boss_quest: true,
};
