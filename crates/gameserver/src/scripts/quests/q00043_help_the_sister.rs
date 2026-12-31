use crate::scripts::quests::pet_ticket_quest::PetTicketQuest;

const COOPER: i32 = 30829;
const GALLADUCCI: i32 = 30097;
const HOBGOBLIN: i32 = 20147;
const DION_GRIZZLY: i32 = 20203;
const DIRE_WOLF: i32 = 20205;
const OL_MAHUM_RANGER: i32 = 20224;
const MONSTER_EYE_SEARCHER: i32 = 20265;
const MONSTER_EYE_GAZER: i32 = 20266;
const ENKU_ORC_HERO: i32 = 20291;
const ENKU_ORC_SHAMAN: i32 = 20292;
const CRAFTED_DAGGER: i32 = 220;
const MAP_PIECE: i32 = 7550;
const MAP: i32 = 7551;
const PET_TICKET: i32 = 7584;
const MIN_LEVEL: i32 = 26;

pub(in crate::scripts) const QUEST: PetTicketQuest = PetTicketQuest {
    id: 43,
    name: "Q00043_HelpTheSister",
    html_dir: "quests/Q00043_HelpTheSister",
    talk_npcs: [COOPER, GALLADUCCI],
    monsters: &[
        DION_GRIZZLY,
        HOBGOBLIN,
        DIRE_WOLF,
        OL_MAHUM_RANGER,
        MONSTER_EYE_SEARCHER,
        MONSTER_EYE_GAZER,
        ENKU_ORC_HERO,
        ENKU_ORC_SHAMAN,
    ],
    min_level: MIN_LEVEL,
    tool: CRAFTED_DAGGER,
    quest_items: [MAP, MAP_PIECE],
    pet_ticket: PET_TICKET,
    no_tool_page: None,
};
