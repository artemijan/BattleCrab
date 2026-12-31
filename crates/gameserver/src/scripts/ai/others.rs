//! Java's `scripts/ai/others/`: the AI scripts not tied to one area —
//! managers, teleporters, services and shared monster behaviours.

pub(in crate::scripts) mod aden_reconstructor_manager;
pub(crate) mod adventure_guildsman;
pub mod adventurers_guide;
pub mod alchemist_manager;
pub mod balthus_knights;
pub mod black_judge;
pub(in crate::scripts) mod black_marketeer_of_mammon;
pub mod castle_chamberlain;
pub(in crate::scripts) mod castle_services;
pub mod clan_hall_auctioneer;
pub mod clan_hall_door_manager;
pub mod clan_hall_manager;
pub(in crate::scripts) mod clan_trader;
pub(crate) mod combat_npcs;
pub(in crate::scripts) mod delusion_teleport;
pub mod dimensional_merchant;
pub(crate) mod energy_seeds;
pub(in crate::scripts) mod fame_manager;
pub(crate) mod fortress_services;
pub mod healer_trainer;
pub(in crate::scripts) mod hermuncus_minion;
pub(in crate::scripts) mod la_vie_en_rose;
pub(in crate::scripts) mod mammons;
pub(in crate::scripts) mod manor_manager;
pub mod mentor_guide;
pub(in crate::scripts) mod minigame;
pub(in crate::scripts) mod misc_npcs;
pub(in crate::scripts) mod mob_behaviours;
pub mod monument_of_heroes;
pub(in crate::scripts) mod mysterious_wizard;
pub(in crate::scripts) mod name_change_ticket;
pub(in crate::scripts) mod nornil_teleport_device;
pub(in crate::scripts) mod npc_buffers;
pub mod oly_buffer;
pub(in crate::scripts) mod oly_manager;
pub(in crate::scripts) mod proclaimer;
pub(crate) mod provisional_halls;
pub(in crate::scripts) mod see_through_silent_move;
pub mod servitors;
pub(in crate::scripts) mod siege_guards;
pub(in crate::scripts) mod star_stones;
pub(in crate::scripts) mod teleport_to_fantasy;
pub(in crate::scripts) mod teleport_to_race_track;
pub(in crate::scripts) mod teleport_to_underground_coliseum;
pub mod teleport_with_charm;
pub(in crate::scripts) mod tersis_herald;
pub(crate) mod training_camp;
pub mod tutorial;
pub(in crate::scripts) mod valakas_teleporters;
pub mod village_masters;
pub(in crate::scripts) mod warrior_fishing_block;
pub(in crate::scripts) mod weaver_olf;
pub mod wyvern_manager;

/// The npc's page for those it serves, and for everyone else.
pub(in crate::scripts) fn page_by(serves: bool, [page, refusal]: [&str; 2]) -> Option<String> {
    Some(if serves { page } else { refusal }.to_string())
}
