//! Hook bodies that several quests share word for word.
//!
//! Java ports a family of look-alike quests as separate classes that repeat
//! the same `onTalk` / `onEvent` / `onKill`; each one differs only in its
//! constants. Here each quest keeps its own file and `QuestScript` impl, and
//! the repeated body lives once in a module below, taking the quest's own
//! data (its npc, items, pages) as parameters. Each module names the quests
//! that call it.

pub(super) mod balthus_awakening;
pub(super) mod borrowed_pages;
pub(super) mod dragon_slayer;
pub(super) mod embryo_avengers;
pub(super) mod exalted;
pub(super) mod faction_daily;
pub(super) mod istina;
pub(super) mod kills;
pub(super) mod mercenary_daily;
pub(super) mod name_of_evil;
pub(super) mod nikola_chain;
pub(super) mod olympiad_daily;
pub(super) mod penny;
pub(super) mod residence_dungeon;
pub(super) mod seven_signs;
pub(super) mod supply_missions;
pub(super) mod talk;
pub(super) mod tavern_tale;
