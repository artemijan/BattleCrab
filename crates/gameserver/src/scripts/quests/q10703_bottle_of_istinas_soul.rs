use crate::scripts::quests::bottle_of_soul::BottleOfSoul;
use crate::scripts::quests::q00150_extreme_challenge_primal_mother_resurrected::QUEST_NAME as PRIMAL_MOTHER_RESURRECTED;

const RUMIESE: i32 = 33293;
const BOTTLE_OF_ISTINAS_SOUL: i32 = 34883;
const MIN_LEVEL: i32 = 97;

pub(in crate::scripts) const QUEST: BottleOfSoul = BottleOfSoul {
    id: 10703,
    name: "Q10703_BottleOfIstinasSoul",
    html_dir: "quests/Q10703_BottleOfIstinasSoul",
    npc: RUMIESE,
    bottle: BOTTLE_OF_ISTINAS_SOUL,
    min_level: MIN_LEVEL,
    boss_quest: PRIMAL_MOTHER_RESURRECTED,
    marks_boss_quest: false,
};
