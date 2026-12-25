//! Mysterious Suggestion - 1 (10748) — port of
//! `dist/game/data/scripts/quests/Q10748_MysteriousSuggestion1/`: two fights
//! in the Ceremony of Chaos for the Butler, for 2000 fame and two mysterious
//! relics, daily, from 85 in a clan of level 3. F176 on the start button.

use crate::scripts::quests::mysterious_suggestion::MysteriousSuggestion;

const TOURNAMENT_REMNANTS_I: i32 = 35544;
const FAME: i32 = 2000;

pub(in crate::scripts) const QUEST: MysteriousSuggestion = MysteriousSuggestion {
    id: 10748,
    name: "Q10748_MysteriousSuggestion1",
    html_dir: "quests/Q10748_MysteriousSuggestion1",
    tournament_remnants: TOURNAMENT_REMNANTS_I,
    fights: 2,
    fame: FAME,
};
