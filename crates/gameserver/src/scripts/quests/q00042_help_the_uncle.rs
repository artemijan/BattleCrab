//! Help the Uncle! (42) — `quests/Q00042_HelpTheUncle`. A level-25 pet-ticket
//! quest: Waters wants a Trident, then 30 map pieces farmed from Monster Eyes to
//! reassemble the Map of Sophya; Sophya reads it and Waters rewards a Pet Ticket.

use crate::scripts::quests::pet_ticket_quest::PetTicketQuest;

// NPCs
const WATERS: i32 = 30828;
const SOPHYA: i32 = 30735;
// Monsters
const MONSTER_EYE_DESTROYER: i32 = 20068;
const MONSTER_EYE_GAZER: i32 = 20266;
// Items
const TRIDENT: i32 = 291;
const MAP_PIECE: i32 = 7548;
const MAP: i32 = 7549;
const PET_TICKET: i32 = 7583;
// Misc
const MIN_LEVEL: i32 = 25;

pub(in crate::scripts) const QUEST: PetTicketQuest = PetTicketQuest {
    id: 42,
    name: "Q00042_HelpTheUncle",
    html_dir: "quests/Q00042_HelpTheUncle",
    talk_npcs: [WATERS, SOPHYA],
    monsters: &[MONSTER_EYE_DESTROYER, MONSTER_EYE_GAZER],
    min_level: MIN_LEVEL,
    tool: TRIDENT,
    quest_items: [MAP, MAP_PIECE],
    pet_ticket: PET_TICKET,
    no_tool_page: Some("30828-03a.html"),
};
