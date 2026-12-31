use crate::{Catalogue, GameData, snapshot};
use std::sync::LazyLock;

const DIST: &str = crate::DIST_GAME;

macro_rules! cached {
    ($cell:ident, $borrow:ident, $ty:ty) => {
        static $cell: LazyLock<$ty> = LazyLock::new(|| {
            snapshot::cached(stringify!($borrow), DIST, || <$ty>::load_from(DIST))
        });

        pub fn $borrow() -> &'static $ty {
            &$cell
        }
    };
    ($cell:ident, $borrow:ident, $owned:ident, $ty:ty) => {
        cached!($cell, $borrow, $ty);

        pub fn $owned() -> Catalogue<$ty> {
            Catalogue::snapshot(&$cell)
        }
    };
}

cached!(ITEMS, items, items_owned, crate::ItemData);
cached!(SKILLS, skills, skills_owned, crate::SkillData);
cached!(NPCS, npcs, npcs_owned, crate::NpcData);
cached!(PETS, pets, pets_owned, crate::pet_data::PetData);
cached!(
    SKILL_TREES,
    skill_trees,
    skill_trees_owned,
    crate::SkillTreeData
);
cached!(
    PLAYER_TEMPLATES,
    player_templates,
    player_templates_owned,
    crate::PlayerTemplateData
);
cached!(SPAWNS, spawns, crate::spawn_data::SpawnData);
cached!(KARMA, karma, crate::karma_loss_data::KarmaLossData);

#[must_use]
pub fn game_data() -> &'static GameData {
    static CELL: LazyLock<GameData> = LazyLock::new(game_data_handles);
    &CELL
}

#[must_use]
pub fn game_data_owned() -> GameData {
    game_data().clone()
}

fn parsed_game_data() -> &'static GameData {
    static CELL: LazyLock<GameData> = LazyLock::new(|| {
        let data = GameData::load_from(DIST);
        store_game_data_snapshots(&data);
        data
    });
    &CELL
}

macro_rules! game_data_catalogues {
    (
        shared { $($shared:ident: $cell:ident),* $(,)? }
        own { $($field:ident: $ty:ty),* $(,)? }
    ) => {
        fn game_data_handles() -> GameData {
            GameData {
                $($shared: Catalogue::snapshot(&$cell),)*
                $($field: {
                    static CELL: LazyLock<$ty> = LazyLock::new(|| {
                        snapshot::load(concat!("game_data.", stringify!($field)), DIST)
                            .unwrap_or_else(|| <$ty>::clone(&parsed_game_data().$field))
                    });
                    Catalogue::snapshot(&CELL)
                },)*
                root: DIST.to_string(),
                combat_caps: crate::CombatCaps::default(),
                gm: crate::GmSettings::default(),
                skill_check: crate::SkillCheckSettings::default(),
                default_access_level: 0,
            }
        }

        fn store_game_data_snapshots(data: &GameData) {
            $(snapshot::store(concat!("game_data.", stringify!($field)), DIST, &*data.$field);)*
        }
    };
}

game_data_catalogues! {
    shared {
        skill_trees: SKILL_TREES,
        skill_data: SKILLS,
        pet_data: PETS,
        spawn_data: SPAWNS,
        karma: KARMA,
    }
    own {
        experience: crate::ExperienceData,
        player_templates: crate::PlayerTemplateData,
        sell_buff_data: crate::sell_buff_data::SellBuffData,
        beauty_shop: crate::beauty_shop::BeautyShopData,
        seed_of_destruction: crate::seed_of_destruction::SeedOfDestructionData,
        pledge_skill_trees: crate::PledgeSkillTreeData,
        stat_bonus: crate::StatBonus,
        action_data: crate::ActionData,
        item_data: crate::ItemData,
        initial_equipment: crate::InitialEquipmentData,
        initial_shortcuts: crate::InitialShortcutData,
        npc_data: crate::NpcData,
        cubic_data: crate::CubicData,
        fishing_data: crate::FishingData,
        arena_events: crate::arena_events::ArenaEventsData,
        four_sepulchers: crate::FourSepulchersData,
        npc_ai_skills: crate::NpcAiSkillIndex,
        hit_condition_bonus: crate::HitConditionBonusData,
        enchant_hp_bonus: crate::EnchantHpBonusData,
        ensoul: crate::EnsoulData,
        elemental_items: crate::elemental_attribute_data::ElementalAttributeData,
        mentor_coins: crate::mentor_coins::MentorCoins,
        combination_items: crate::combination_items::CombinationItemsData,
        alchemy: crate::alchemy_data::AlchemyData,
        monster_book: crate::monster_book::MonsterBook,
        appearance: crate::appearance_data::AppearanceData,
        item_crystallization: crate::item_crystallization::ItemCrystallizationData,
        clan_levels: crate::clan_level_data::ClanLevelData,
        clan_masteries: crate::clan_mastery_data::ClanMasteryData,
        clan_shop: crate::clan_shop_data::ClanShopData,
        daily_missions: crate::daily_mission_data::DailyMissionData,
        agathions: crate::AgathionData,
        experience_loss: crate::ExperienceLossData,
        map_region: crate::MapRegionData,
        zone_data: crate::ZoneData,
        door_data: crate::DoorData,
        static_object_data: crate::StaticObjectData,
        shuttles: crate::shuttle_data::ShuttleData,
        fences: crate::fence_data::FenceData,
        pet_skills: crate::pet_skill_data::PetSkillData,
        buy_lists: crate::BuyListData,
        multisells: crate::MultisellData,
        instance_templates: crate::instance_data::InstanceData,
        item_auctions: crate::item_auction_data::ItemAuctionData,
        scheme_buffer: crate::SchemeBufferData,
        hennas: crate::HennaData,
        manor: crate::manor_data::ManorData,
        recipes: crate::RecipeData,
        routes: crate::RouteData,
        sayune: crate::sayune_data::SayuneData,
        categories: crate::CategoryData,
        class_list: crate::class_list_data::ClassListData,
        cursed_weapons: crate::CursedWeaponData,
        siege_towers: rustc_hash::FxHashMap<i32, Vec<crate::model::siege::SiegeSpawn>>,
        flame_tower_zones: rustc_hash::FxHashMap<i32, Vec<Vec<i32>>>,
        siege_settings: crate::siege_data::SiegeSettings,
        siege_schedule: rustc_hash::FxHashMap<i32, crate::siege_data::SiegeScheduleEntry>,
        residence_restart_points: rustc_hash::FxHashMap<i32, crate::castle_zone_data::CastleRespawnPoints>,
        fort_siege: crate::fort_data::FortSiegeData,
        clan_halls: rustc_hash::FxHashMap<i32, crate::model::clan_hall::ClanHall>,
        castle_siege_guards: crate::castle_siege_guards::CastleSiegeGuards,
        residence_functions: crate::residence_function_data::ResidenceFunctionData,
        teleporters: crate::TeleporterData,
        transforms: crate::TransformData,
        armor_sets: crate::armor_set_data::ArmorSetData,
        enchant: crate::EnchantData,
        enchant_skill_groups: crate::EnchantSkillGroups,
        variations: crate::VariationData,
        options: crate::OptionData,
        admin: crate::AdminData,
    }
}

/// # Panics
///
/// When a file cannot be written.
pub fn with_datapack_files<T>(files: &[(&str, &str)], load: impl FnOnce(&str) -> T) -> T {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "l2r_datapack_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let out = load(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(root);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same<T: serde::Serialize>(name: &str, game_data: &T, standalone: &T) {
        assert!(
            postcard::to_allocvec(game_data).unwrap() == postcard::to_allocvec(standalone).unwrap(),
            "{name}: the standalone load differs from GameData's"
        );
    }

    #[test]
    fn shared_catalogues_match_the_game_data_parse() {
        use crate::{SkillData, SkillTreeData, karma_loss_data::KarmaLossData};
        use crate::{pet_data::PetData, spawn_data::SpawnData};
        let parsed = parsed_game_data();
        same(
            "skill_data",
            &*parsed.skill_data,
            &SkillData::load_from(DIST),
        );
        same(
            "skill_trees",
            &*parsed.skill_trees,
            &SkillTreeData::load_from(DIST),
        );
        same(
            "spawn_data",
            &*parsed.spawn_data,
            &SpawnData::load_from(DIST),
        );
        same("pet_data", &*parsed.pet_data, &PetData::load_from(DIST));
        same("karma", &*parsed.karma, &KarmaLossData::load_from(DIST));
    }
}
