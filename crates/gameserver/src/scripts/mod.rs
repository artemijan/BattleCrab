//! The compiled-in scripts — the Rust counterpart of
//! `dist/game/data/scripts/**.java` (which Java compiles at boot; here each
//! script is a module registering a `QuestScript` trait object in
//! [`build_registry`]). Framework in `game_loop/quests.rs`; this module is
//! only the content.

/// The 60 village masters that the clan and alliance dialogs both attach to —
/// Java's identical `NPCS` array in `ClanMaster` and `AllianceMaster`.
///
/// One list, because it is one fact: these are *the village masters*. Both
/// scripts serve every one of them from a single page set numbered against a
/// virtual npc id (`9000-NN` / `9001-NN`), so a master present in one list and
/// absent from the other would answer one dialog and silently ignore the other.
pub(crate) const VILLAGE_MASTERS: [i32; 60] = [
    30026, 30031, 30037, 30066, 30070, 30109, 30115, 30120, 30154, 30174, //
    30175, 30176, 30187, 30191, 30195, 30288, 30289, 30290, 30297, 30358, //
    30373, 30462, 30474, 30498, 30499, 30500, 30503, 30504, 30505, 30508, //
    30511, 30512, 30513, 30520, 30525, 30565, 30594, 30595, 30676, 30677, //
    30681, 30685, 30687, 30689, 30694, 30699, 30704, 30845, 30847, 30849, //
    30854, 30857, 30862, 30865, 30894, 30897, 30900, 30905, 30910, 30913,
];
mod additional_services_advisor;
pub mod alliance_master;
pub mod andreas_raid;
pub mod antharas;
mod antharas_lair;
mod area_ambushes;
pub(crate) mod atingo;
pub mod attribute_master;
pub(crate) mod aztacan_area;
pub mod baby_pets;
pub mod baium;
mod balthus_knights;
mod banking_auto_convert;
mod bee_hive;
pub(crate) mod beoro;
pub mod castle_chamberlain;
mod castle_services;
mod castle_side_effect;
mod cave_maiden;
pub mod chaotic_bosses;
pub mod clan_dungeon;
pub mod clan_hall_auctioneer;
pub mod clan_hall_door_manager;
pub mod clan_hall_manager;
pub mod clan_master;
pub(crate) mod clan_stronghold_device;
pub mod continued_raid_battle;
pub mod core_boss;
pub mod ctf;
pub mod dark_elf_change1;
pub mod deathmatch;
mod delevel_manager;
mod deton;
mod dragon_valley;
pub(crate) mod dream_dungeon;
pub mod dwarf_change1;
pub mod dwarf_change2;
pub mod dwelling_of_spirits;
pub mod elf_human_change1;
pub mod elf_human_change2;
mod elpies;
mod energy_of_insolence;
mod evas_avatar;
mod faction_system;
pub(crate) mod fairy_invaded_lands;
pub mod first_class_transfer_talk;
mod frost_lord_availability;
mod frost_lord_castle_zone;
mod game_assistant;
pub(crate) mod garden_of_authority;
pub(crate) mod giran_zone_effect;
pub mod glakias;
pub mod golberg_room;
pub(crate) mod guards;
mod hellbound_npcs;
mod hellbound_raids;
mod ivory_tower_teleport_zones;
pub mod kelbim_fortress_manager;
pub mod kelbim_fortress_npc_action;
pub mod kelbim_raid;
mod kerr;
pub mod kuka;
pub(crate) mod lands_of_shadow;
pub mod last_imperial_tomb;
pub mod leonas_dungeon;
pub mod long_time_events;
mod misc_npcs;
mod mob_behaviours;
pub mod monster_arena;
pub mod monument_of_heroes;
pub mod newbie_guide;
pub mod nobless_master;
pub mod npc_location_info;
pub mod oly_buffer;
mod oly_manager;
pub mod orc_change1;
pub mod orc_dark_elf_change2;
pub(crate) mod orc_fortress;
mod orfen;
pub(crate) mod others_small;
pub mod pagan_temple_manager;
pub mod pagan_temple_monster_guard;
pub mod pagan_temple_npcs;
pub(crate) mod phantom_mask_effect;
mod plains_of_dion;
mod primeval_buffs;
mod proclaimer;
mod provisional_halls;
mod pytan;
pub mod queen_ant;
pub mod queen_ant_lair;
pub mod quest_common;
mod rabbits;
mod race;
pub(crate) mod race_quests;
pub(crate) mod ranking_skill_bonuses;
mod residence_of_king_ignis;
mod residence_of_king_petram;
mod residence_of_king_procella;
mod residence_of_queen_nebula;
pub mod scarlet_van_halisha;
pub(crate) mod seven_signs_dungeons;
pub mod seven_signs_rbs;
pub mod shared_zone;
pub(crate) mod sin_eater;
pub mod squash_events;
mod tarba;
mod teleport_to_race_track;
pub mod teleport_with_charm;
pub mod timed_hunting;
mod toma;
pub mod tower_of_insolence_bosses;
pub mod town_gatekeepers;
pub mod training_zone;
mod transmog;
pub mod tvt;
pub(crate) mod underground_labyrinth;
pub mod valakas_temple;
pub mod vulcan;
pub mod water_temple;
mod wedding;
pub mod wyvern_manager;
pub(crate) mod yand;
mod zaken;

use std::sync::Arc;

use crate::game_loop::quests::{QuestRegistry, QuestScript};

/// Java's `ScriptEngineManager.executeScriptList()` + the `Quest`
/// constructor self-registration, collapsed into one boot-time list.
pub fn build_registry() -> QuestRegistry {
    let mut scripts: Vec<Arc<dyn QuestScript>> = vec![
        Arc::new(alliance_master::AllianceMaster),
        Arc::new(clan_master::ClanMaster),
        Arc::new(newbie_guide::NewbieGuide),
        // Salvation S8 — the Ertheia class transfers and their instances.
        Arc::new(wyvern_manager::WyvernManager),
        Arc::new(oly_buffer::OlyBuffer),
        Arc::new(oly_manager::OlyManager),
        Arc::new(monument_of_heroes::MonumentOfHeroes),
        Arc::new(nobless_master::NoblessMaster),
        // Essence milestone 6 — the custom scripts.
        Arc::new(banking_auto_convert::BankingAutoConvert),
        Arc::new(delevel_manager::DelevelManager),
        Arc::new(faction_system::FactionSystem),
        Arc::new(transmog::Transmog),
        Arc::new(wedding::Wedding),
        Arc::new(attribute_master::AttributeMaster),
        Arc::new(npc_location_info::NpcLocationInfo),
        // Essence E12.3 — the LongTimeEvent scripts' NPCs.
        Arc::new(long_time_events::LegendOfTheWaterTemple),
        Arc::new(long_time_events::LeonasDungeonEvent),
        Arc::new(long_time_events::ContinuedRaid),
        Arc::new(long_time_events::DefeatTheQueen),
        Arc::new(long_time_events::BattleWithKeber),
        Arc::new(long_time_events::HolidayOutOfSchedule),
        Arc::new(long_time_events::BlossomFestival),
        Arc::new(long_time_events::ChefMonkeyEvent),
        Arc::new(long_time_events::EveTheFortuneTeller),
        Arc::new(long_time_events::FortuneHunters),
        Arc::new(long_time_events::BalthusFestival),
        Arc::new(long_time_events::BlackCoupon),
        Arc::new(long_time_events::CrossEvent),
        Arc::new(long_time_events::SecretShop),
        Arc::new(long_time_events::GoldenWheel),
        // Squash before Watermelon: both answer Buzz the Cat, and Java's
        // load order lets Watermelon's page land last.
        Arc::new(squash_events::SquashEvent),
        Arc::new(squash_events::WatermelonNinja),
        Arc::new(squash_events::MerrySquashmas),
        // Essence E12.2 — the race village-master class transfers.
        Arc::new(dark_elf_change1::DarkElfChange1),
        Arc::new(first_class_transfer_talk::FirstClassTransferTalk),
        Arc::new(elf_human_change1::ElfHumanChange1::fighter()),
        Arc::new(elf_human_change1::ElfHumanChange1::wizard()),
        Arc::new(elf_human_change2::ElfHumanChange2::fighter()),
        Arc::new(elf_human_change2::ElfHumanChange2::wizard()),
        Arc::new(elf_human_change2::ElfHumanChange2::cleric()),
        Arc::new(dwarf_change2::DwarfChange2::blacksmith()),
        Arc::new(dwarf_change2::DwarfChange2::warehouse()),
        Arc::new(dwarf_change1::DwarfChange1::blacksmith()),
        Arc::new(dwarf_change1::DwarfChange1::warehouse()),
        Arc::new(orc_change1::OrcChange1),
        Arc::new(orc_dark_elf_change2::Change2::orc()),
        Arc::new(orc_dark_elf_change2::Change2::dark_elf()),
        Arc::new(teleport_to_race_track::TeleportToRaceTrack),
        Arc::new(last_imperial_tomb::LastImperialTomb),
        Arc::new(timed_hunting::TimedHunting),
        Arc::new(kelbim_fortress_manager::KelbimFortressManager),
        Arc::new(kelbim_fortress_npc_action::KelbimFortressNpcAction),
        Arc::new(kelbim_raid::KelbimFortressKelbimFirst),
        Arc::new(kelbim_raid::KelbimFortressKelbimSecond),
        Arc::new(kelbim_raid::KelbimFortressKelbimGuards),
        Arc::new(pagan_temple_manager::PaganTempleManager),
        Arc::new(pagan_temple_npcs::PaganTempleEliNpc),
        Arc::new(pagan_temple_npcs::PaganTempleJulNpc),
        Arc::new(pagan_temple_monster_guard::PaganTempleMonsterGuard),
        Arc::new(andreas_raid::PaganTempleAndreasVanHolterNormal),
        Arc::new(andreas_raid::PaganTempleAndreasVanHolterBloody),
        Arc::new(andreas_raid::PaganTempleAndreasAkolyth),
        Arc::new(training_zone::TrainingZone),
        Arc::new(baium::Baium),
        Arc::new(castle_chamberlain::CastleChamberlain),
        Arc::new(clan_hall_auctioneer::ClanHallAuctioneer),
        Arc::new(clan_hall_door_manager::ClanHallDoorManager),
        Arc::new(clan_hall_manager::ClanHallManager),
        Arc::new(teleport_with_charm::TeleportWithCharm),
        Arc::new(ctf::Ctf),
        Arc::new(tvt::Tvt),
        Arc::new(deathmatch::Deathmatch),
        Arc::new(elpies::Elpies),
        Arc::new(rabbits::Rabbits),
        Arc::new(race::Race),
        // ai/areas — slice 1: talk/teleporter NPCs.
        Arc::new(toma::Toma),
        Arc::new(yand::Yand),
        Arc::new(underground_labyrinth::UndergroundLabyrinthGuide),
        Arc::new(underground_labyrinth::UndergroundLabyrinthMonsters),
        Arc::new(orc_fortress::GregSentry),
        Arc::new(orc_fortress::GateKeeper),
        Arc::new(orc_fortress::LogisticOfficer),
        Arc::new(orc_fortress::RunnersOrcs),
        Arc::new(ranking_skill_bonuses::RankingSkillBonuses),
        Arc::new(town_gatekeepers::TownGatekeepers),
        // ai/areas — slice 2: the small combat scripts.
        Arc::new(cave_maiden::CaveMaiden),
        Arc::new(pytan::Pytan),
        Arc::new(plains_of_dion::PlainsOfDion),
        // ai/others — slice 2: the castle staff (CastleSideEffect is skipped —
        // it pushes the later-chronicle `ExCastleState`).
        Arc::new(castle_services::CastleBlacksmith),
        Arc::new(castle_services::CastleWarehouse),
        Arc::new(castle_services::CastleMercenaryManager),
        Arc::new(castle_services::CastleDoorManager),
        Arc::new(castle_services::CastleSiegeManager),
        Arc::new(castle_services::CastleTeleporter),
        // ai/others — slice 3: the small combat behaviours.
        Arc::new(mob_behaviours::PolymorphingOnAttack),
        Arc::new(mob_behaviours::PolymorphingAngel),
        Arc::new(mob_behaviours::TimakOrcTroopLeader),
        Arc::new(mob_behaviours::FleeMonsters),
        Arc::new(mob_behaviours::FairyTrees),
        Arc::new(mob_behaviours::NonLethalableNpcs),
        // ai/others — slice 5: the talk/utility tail.
        Arc::new(misc_npcs::ArenaManager),
        Arc::new(misc_npcs::SymbolMaker),
        Arc::new(misc_npcs::RandomWalkingGuards),
        // ai/areas — the Essence slice (E12.4a1): the kill ambushes, the
        // Primeval Isle buffs, the Lair of Antharas and Tarba.
        Arc::new(area_ambushes::Cemetery),
        Arc::new(area_ambushes::FieldOfMassacre),
        Arc::new(area_ambushes::PlainsOfGlory),
        Arc::new(area_ambushes::SilentValley),
        Arc::new(area_ambushes::WarTornPlains),
        Arc::new(area_ambushes::WastelandOasis),
        Arc::new(area_ambushes::SelMahumThief),
        Arc::new(primeval_buffs::SayhaBuff),
        Arc::new(primeval_buffs::BurningBuff),
        Arc::new(antharas_lair::Tarr),
        Arc::new(antharas_lair::Karim),
        Arc::new(tarba::Tarba),
        // E12.4a2: Bee Hive and Dragon Valley.
        Arc::new(bee_hive::BeeHive),
        Arc::new(dragon_valley::DragonValleySaturdaySpawn),
        Arc::new(balthus_knights::Fellow),
        // E12.4a3: the rest of the small area NPCs.
        Arc::new(balthus_knights::Ateld),
        Arc::new(kerr::Kerr),
        Arc::new(evas_avatar::EvasAvatar),
        Arc::new(hellbound_npcs::HellboundMessenger),
        Arc::new(hellbound_npcs::CitadelTeleport),
        // E12.4b1: the zone switches.
        Arc::new(giran_zone_effect::GiranZoneEffect),
        Arc::new(ivory_tower_teleport_zones::IvoryTowerTeleportZones),
        // E12.4b2: the Hellbound Saturday raids.
        Arc::new(hellbound_raids::Satina),
        Arc::new(hellbound_raids::Ryuminir),
        Arc::new(fairy_invaded_lands::FairyInvadedLands),
        // E12.4b3: Tower of Insolence drops, Frost Lord days.
        Arc::new(energy_of_insolence::EnergyOfInsolence),
        Arc::new(frost_lord_availability::FrostLordAvailability),
        // E12.4b4: Frost Lord's Castle.
        Arc::new(frost_lord_castle_zone::FrostLordCastleZone),
        // E12.4b5: the Dwelling of Spirits residences.
        Arc::new(residence_of_king_ignis::ResidenceOfKingIgnis),
        Arc::new(residence_of_queen_nebula::ResidenceOfQueenNebula),
        Arc::new(residence_of_king_procella::ResidenceOfKingProcella),
        Arc::new(residence_of_king_petram::ResidenceOfKingPetram),
        // E12.4b6: Radin in the Garden of Authority.
        Arc::new(garden_of_authority::GardenOfAuthority),
        // E12.4b7: the Lands of Shadow's Mother Trees.
        Arc::new(lands_of_shadow::LandsOfShadow),
        // E12.4b8: the Seven Signs dungeons.
        Arc::new(seven_signs_dungeons::SevenSignsDungeons),
        // E12.4b9: Aztacan's ritual and Siben.
        Arc::new(aztacan_area::AztacanArea),
        // E12.4c1: small `ai/others`.
        Arc::new(others_small::SeeThroughSilentMove),
        Arc::new(others_small::TrainingDummy),
        Arc::new(others_small::DivineBeast),
        Arc::new(others_small::FirstLoginBuffs),
        // E12.4c2: Atingo and Beoro.
        Arc::new(atingo::Atingo),
        Arc::new(beoro::Beoro),
        // E12.4c3: the guards.
        Arc::new(guards::TalkingGuards),
        Arc::new(guards::SiegeGuards),
        // E12.4c5: Deton, the Clan Stronghold Device, the provisional halls
        // and the castle side greeting.
        Arc::new(deton::Deton),
        Arc::new(clan_stronghold_device::ClanStrongholdDevice),
        Arc::new(provisional_halls::ProvisionalHalls),
        Arc::new(castle_side_effect::CastleSideEffect),
        // E12.4c6: the castle proclaimers and the class-change advisors.
        Arc::new(proclaimer::Proclaimer),
        Arc::new(additional_services_advisor::AdditionalServicesAdvisor),
        // E12.4c7: the Dimensional Merchant.
        Arc::new(game_assistant::GameAssistant),
        // E12.4d1: the Essence Antharas.
        Arc::new(antharas::Antharas),
        Arc::new(antharas::AntharasEntrance),
        // E12.4d2: the simple grand bosses.
        Arc::new(core_boss::Core),
        Arc::new(orfen::Orfen),
        Arc::new(queen_ant::QueenAnt),
        Arc::new(zaken::Zaken),
        // E12.4d4: Scarlet van Halisha's skill AI (the tomb is above).
        Arc::new(scarlet_van_halisha::ScarletVanHalisha),
        // E12.4d5: the Seal of Shillien's daily boss.
        Arc::new(chaotic_bosses::ChaoticBosses),
        // E12.4d6: the Tower of Insolence bosses.
        Arc::new(tower_of_insolence_bosses::WeeklyBoss::anais()),
        Arc::new(tower_of_insolence_bosses::WeeklyBoss::galaxia()),
        Arc::new(tower_of_insolence_bosses::WeeklyBoss::juriel()),
        Arc::new(tower_of_insolence_bosses::WeeklyBoss::phiriel()),
        Arc::new(tower_of_insolence_bosses::RamdalGroup),
        // E12.4d6: Vulcan.
        Arc::new(vulcan::VulcanLair),
        Arc::new(vulcan::Vulcan),
        Arc::new(vulcan::FireSpirit),
        // E12.4d7: Kuka, the Seven Signs raid bosses and Glakias.
        Arc::new(kuka::Kuka),
        Arc::new(seven_signs_rbs::SevenSignsRBs),
        Arc::new(glakias::Glakias::easy()),
        Arc::new(glakias::Glakias::hard()),
        // E12.4e1: Golberg's Room, Queen Ant's Lair and Leona's Dungeon.
        Arc::new(golberg_room::GolbergRoom),
        Arc::new(queen_ant_lair::QueenAntLair),
        Arc::new(leonas_dungeon::LeonasDungeon),
        // E12.4e2: the Monster Arena and the Water Temple.
        Arc::new(monster_arena::MonsterArena),
        Arc::new(water_temple::WaterTemple),
        // E12.4e3:
        Arc::new(continued_raid_battle::ContinuedRaidBattle),
        // E12.4e4:
        Arc::new(clan_dungeon::ClanDungeon),
        // E12.4e5:
        Arc::new(dwelling_of_spirits::DwellingOfSpirits),
        // E12.4e6:
        Arc::new(valakas_temple::ValakasTemple),
        Arc::new(valakas_temple::DummyIfrit),
        Arc::new(valakas_temple::TombStone),
        Arc::new(valakas_temple::ValakasHermit),
        Arc::new(valakas_temple::ValakasTempleTeleport),
        // E12.4e7:
        Arc::new(dream_dungeon::DreamPriestess),
        Arc::new(dream_dungeon::cat_guilds_lair::CatGuildsLair),
        Arc::new(dream_dungeon::cat_guilds_lair::TeleporterCat),
        Arc::new(dream_dungeon::cat_guilds_lair::ElvenElderCat),
        Arc::new(dream_dungeon::gustavs_manor::GustavsManor),
        Arc::new(dream_dungeon::gustavs_manor::Rascal),
        Arc::new(dream_dungeon::gustavs_manor::WoodHorse),
        // E12.4e8:
        Arc::new(dream_dungeon::benedicts_monastery::BenedictsMonastery),
        Arc::new(dream_dungeon::benedicts_monastery::HolyGrailsRaider),
        Arc::new(dream_dungeon::benedicts_monastery::HolyGrail),
        Arc::new(dream_dungeon::draconid_fortress::DraconidFortress),
        Arc::new(dream_dungeon::draconid_fortress::RedDraconidTraitor),
        Arc::new(dream_dungeon::ventus_temple::VentusTemple),
        Arc::new(dream_dungeon::ventus_temple::VentusMaid),
        Arc::new(dream_dungeon::ventus_temple::BrokenBallista),
    ];
    // The Essence race lines, Q10001–Q10164.
    scripts.extend(
        race_quests::all()
            .into_iter()
            .map(|q| Arc::new(q) as Arc<dyn QuestScript>),
    );
    QuestRegistry::new(scripts)
}
