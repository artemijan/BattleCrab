//! Mysterious Suggestion - 2 (10749) — port of
//! `dist/game/data/scripts/quests/Q10749_MysteriousSuggestion2/`: five fights
//! in the Ceremony of Chaos for the Butler, for 3000 fame and two mysterious
//! relics, daily, from 85 in a clan of level 3. F176 on the start button.

use crate::scripts::quests::mysterious_suggestion::MysteriousSuggestion;

const TOURNAMENT_REMNANTS_II: i32 = 35551;
const FAME: i32 = 3000;

pub(in crate::scripts) const QUEST: MysteriousSuggestion = MysteriousSuggestion {
    id: 10749,
    name: "Q10749_MysteriousSuggestion2",
    html_dir: "quests/Q10749_MysteriousSuggestion2",
    tournament_remnants: TOURNAMENT_REMNANTS_II,
    fights: 5,
    fame: FAME,
};
