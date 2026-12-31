use crate::scripts::quests::pet_ticket_quest::PetTicketQuest;

const LUNDY: i32 = 30827;
const DRIKUS: i32 = 30505;
const MAILLE_GUARD: i32 = 20921;
const MAILLE_SCOUT: i32 = 20920;
const MAILLE_LIZARDMAN: i32 = 20919;
const WORK_HAMMER: i32 = 168;
const GEMSTONE_FRAGMENT: i32 = 7552;
const GEMSTONE: i32 = 7553;
const PET_TICKET: i32 = 7585;
const MIN_LEVEL: i32 = 24;

pub(in crate::scripts) const QUEST: PetTicketQuest = PetTicketQuest {
    id: 44,
    name: "Q00044_HelpTheSon",
    html_dir: "quests/Q00044_HelpTheSon",
    talk_npcs: [LUNDY, DRIKUS],
    monsters: &[MAILLE_GUARD, MAILLE_LIZARDMAN, MAILLE_SCOUT],
    min_level: MIN_LEVEL,
    tool: WORK_HAMMER,
    quest_items: [GEMSTONE, GEMSTONE_FRAGMENT],
    pet_ticket: PET_TICKET,
    no_tool_page: Some("30827-03a.html"),
};
