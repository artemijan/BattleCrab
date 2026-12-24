//! Static data loaders — ports of `data/xml/*`, reading the existing
//! `dist/game/data` XML. Added per milestone; G3 covers the character-creation
//! set (experience table + player templates).

pub mod action_data;
pub mod admin_data;
pub mod agathion_data;
pub mod alchemy_data;
pub mod appearance_data;
pub mod arena_events;
pub mod armor_set_data;
pub mod beauty_shop;
pub mod buy_list_data;
pub mod castle_siege_guards;
pub mod castle_zone_data;
pub mod category_data;
pub mod clan_hall_data;
pub mod clan_level_data;
pub mod clan_mastery_data;
pub mod clan_shop_data;
pub mod class_list_data;
pub mod combination_items;
pub mod cubic_data;
pub mod cursed_weapon_data;
pub mod daily_mission_data;
/// The real datapack, loaded once per test process — the fixture every test
/// that wants dist content should go through.
#[cfg(test)]
pub(crate) mod dist;
pub mod door_data;
pub mod elemental_attribute_data;
pub mod enchant_data;
pub mod enchant_hp_bonus;
pub mod enchant_item_options;
pub mod enchant_skill_groups;
pub mod ensoul_data;
pub mod experience;
pub mod experience_loss_data;
pub mod fence_data;
pub mod fishing_data;
pub mod fort_data;
pub mod four_sepulchers_data;
pub mod henna_data;
pub mod hit_condition_bonus;
pub mod htm_cache;
pub mod initial_equipment;
pub mod initial_shortcut;
pub mod instance_data;
pub mod item_auction_data;
pub mod item_cond;
pub mod item_crystallization;
pub mod item_data;
pub mod karma_loss_data;
pub mod manor_data;
pub mod map_region;
pub mod mentor_coins;
pub mod monster_book;
pub mod multisell_data;
pub mod npc_ai_skills;
pub mod npc_data;
pub mod option_data;
pub mod pet_data;
pub mod pet_skill_data;
pub mod player_template;
pub mod pledge_skill_tree;
pub mod recipe_data;
pub mod residence_function_data;
pub mod route_data;
pub mod sayune_data;
pub mod scheme_buffer;
pub mod seed_of_destruction;
pub mod sell_buff_data;
pub mod shuttle_data;
pub mod siege_data;
pub mod skill_data;
pub mod skill_expr;
pub mod skill_tree;
/// The test fixtures' binary cache of the parsed catalogues. Test-only: the
/// server parses the datapack it was pointed at, every boot.
#[cfg(test)]
pub(crate) mod snapshot;
pub mod spawn_data;
pub mod stat_bonus;
pub mod static_object_data;
pub mod teleporter_data;
pub mod transform_data;
pub mod variation_data;
pub mod xml;
pub mod zone_data;

pub use action_data::ActionData;
pub use admin_data::AdminData;
pub use agathion_data::AgathionData;
pub use buy_list_data::BuyListData;
pub use category_data::CategoryData;
pub use cubic_data::CubicData;
pub use cursed_weapon_data::CursedWeaponData;
pub use door_data::DoorData;
pub use enchant_data::EnchantData;
pub use enchant_hp_bonus::EnchantHpBonusData;
pub use enchant_skill_groups::EnchantSkillGroups;
pub use ensoul_data::EnsoulData;
pub use experience::ExperienceData;
pub use experience_loss_data::ExperienceLossData;
pub use fishing_data::FishingData;
pub use four_sepulchers_data::FourSepulchersData;
pub use henna_data::HennaData;
pub use hit_condition_bonus::HitConditionBonusData;
pub use initial_equipment::InitialEquipmentData;
pub use initial_shortcut::InitialShortcutData;
pub use item_data::ItemData;
pub use karma_loss_data::KarmaLossData;
pub use map_region::MapRegionData;
pub use multisell_data::MultisellData;
pub use npc_ai_skills::{AiSkillScope, NpcAiSkillIndex, NpcAiSkills};
pub use npc_data::NpcData;
pub use option_data::OptionData;
pub use player_template::PlayerTemplateData;
pub use pledge_skill_tree::PledgeSkillTreeData;
pub use recipe_data::RecipeData;
pub use route_data::RouteData;
pub use scheme_buffer::SchemeBufferData;
pub use skill_data::SkillData;
pub use skill_tree::SkillTreeData;
pub use spawn_data::SpawnData;
pub use stat_bonus::StatBonus;
pub use static_object_data::StaticObjectData;
pub use teleporter_data::TeleporterData;
pub use transform_data::TransformData;
pub use variation_data::VariationData;
pub use zone_data::ZoneData;

/// The in-repo datapack root, for the tests that load the real XML rather than
/// a synthetic fixture.
///
/// `CARGO_MANIFEST_DIR` resolves at compile time, so this holds regardless of
/// which directory the test binary is run from — and unlike the `DATAPACK_ROOT`
/// override, it cannot be pointed somewhere else, which is the property the
/// loader tests need. Integration tests and the `tools` crate spell their own
/// out: `CARGO_MANIFEST_DIR` is per-crate, so this exact relative path only
/// means "the repo's datapack" from inside `crates/gameserver`.
///
/// The `bench-api` arm is not decoration: `game_loop::bench_api::DIST_ROOT` is
/// this same path, and that module compiles **without** `cfg(test)`. Gated on
/// `test` alone, the benches stop building — which no ordinary `cargo check`,
/// `clippy` or `nextest` run notices, because none of them turns the feature
/// on. Keep the two cfgs in step.
#[cfg(any(test, feature = "bench-api"))]
pub(crate) const DIST_GAME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game/");

/// The static game data bundle owned by the game thread (Java: the swarm of
/// `*Data.getInstance()` singletons, here a plain struct — decision #4).
/// `Player.ini` stat ceilings + the flat run-speed boost — the tuning values
/// the stat finalizers clamp/offset with (`MaxPAtk`/`MaxEvasion`/…,
/// `RunSpeedBoost`). Carried on `GameData` so the stat engine
/// (`Player::recalculate_stats`, `recompute_npc_stats_from_buffs`) reads them
/// without threading `CharacterConfig` through the whole pipeline. Defaults are
/// this dist's Player.ini values (which the finalizers used to hardcode);
/// production overwrites them from the parsed config at boot (`main.rs`), tests
/// keep the defaults.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct CombatCaps {
    pub run_spd_boost: f64,
    pub max_p_atk: f64,
    pub max_m_atk: f64,
    pub max_p_crit_rate: f64,
    pub max_m_crit_rate: f64,
    /// `MaxPSkillCritRate` (2000) — `PSkillCritRateFinalizer`'s playable
    /// ceiling and the top of the physical-skill crit roll's clamp.
    pub max_p_skill_crit_rate: f64,
    pub max_p_atk_speed: f64,
    pub max_m_atk_speed: f64,
    pub max_evasion: f64,
    pub max_run_speed: f64,
    /// `MaxRunSpeedSummon` (350) — `SummonStat`'s own ceiling. Separate from
    /// `max_run_speed` because Java overrides the finalizer for summons only:
    /// a plain NPC is uncapped.
    pub max_run_speed_summon: f64,
    /// `MaxHP` (150 000) — `MaxHpFinalizer`'s player ceiling.
    pub max_hp: f64,
    /// `MaxBuffAmount` (24) — good-buff slot cap, see [`crate::config::character::CharacterConfig::max_buff_count`].
    pub max_buff_count: i32,
    /// `MaxDanceAmount` (12) — dance/song slot cap.
    pub max_dance_count: i32,
    /// `MaxTriggeredBuffAmount` (12) — the triggered-skill buff slot cap.
    pub max_triggered_buff_count: i32,
}

impl Default for CombatCaps {
    fn default() -> Self {
        Self {
            run_spd_boost: 35.0,
            max_p_atk: 999_999.0,
            max_m_atk: 999_999.0,
            max_p_crit_rate: 500.0,
            max_m_crit_rate: 200.0,
            max_p_skill_crit_rate: 2000.0,
            max_p_atk_speed: 1500.0,
            max_m_atk_speed: 1999.0,
            max_evasion: 250.0,
            max_run_speed: 300.0,
            max_run_speed_summon: 350.0,
            max_hp: 150_000.0,
            max_buff_count: 24,
            max_dance_count: 12,
            max_triggered_buff_count: 12,
        }
    }
}

/// GM login-state / hero-aura settings from `General.ini` (`Config.GM_*`).
/// Carried on `GameData` the same way as [`CombatCaps`] so the enter-world
/// flow and packet builders (`Player::from_char` hero aura, `UserInfo`) read
/// them off `world.data` without threading `GeneralConfig` through the
/// pipeline. Defaults are the Java `Config` fallbacks (all `false`);
/// production overwrites them from the parsed config at boot (`main.rs`),
/// tests keep the defaults.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct GmSettings {
    pub hero_aura: bool,
    pub startup_builder_hide: bool,
    pub startup_invulnerable: bool,
    pub startup_invisible: bool,
    pub startup_silence: bool,
    pub startup_auto_list: bool,
    pub startup_diet_mode: bool,
    /// `GMGiveSpecialSkills` / `GMGiveSpecialAuraSkills` — hand a GM the
    /// convenience kits at enter-world. Session-only: Java grants them with
    /// `addSkill(skill, false)`.
    pub give_special_skills: bool,
    pub give_special_aura_skills: bool,
}

/// `General.ini`'s `SkillCheck*` trio, carried on [`GameData`] because the only
/// consumer is `Player::from_char`, which runs against `&GameData` and never
/// sees the live `World`. Same shape as [`GmSettings`] beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct SkillCheckSettings {
    /// `SkillCheckEnable` — run the check at all.
    pub enable: bool,
    /// `SkillCheckRemove` — remove what fails, rather than only reporting it.
    pub remove: bool,
    /// `SkillCheckGM` — also check a GM. **False on this dist**, which
    /// *exempts* them.
    pub gm: bool,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct GameData {
    pub experience: ExperienceData,
    pub player_templates: PlayerTemplateData,
    pub skill_trees: SkillTreeData,
    /// `SellBuffData.xml` — the skills a player buff shop may list.
    pub sell_buff_data: sell_buff_data::SellBuffData,
    /// `BeautyShop.xml`.
    pub beauty_shop: beauty_shop::BeautyShopData,
    pub seed_of_destruction: seed_of_destruction::SeedOfDestructionData,
    /// Clan (pledge/sub-pledge) skill trees — see [`PledgeSkillTreeData`].
    pub pledge_skill_trees: PledgeSkillTreeData,
    pub stat_bonus: StatBonus,
    pub action_data: ActionData,
    pub item_data: ItemData,
    pub initial_equipment: InitialEquipmentData,
    pub initial_shortcuts: InitialShortcutData,
    pub skill_data: SkillData,
    pub npc_data: NpcData,
    pub cubic_data: CubicData,
    pub fishing_data: FishingData,
    /// The arenas of Krateis' Cube and the Underground Coliseum.
    pub arena_events: arena_events::ArenaEventsData,
    pub four_sepulchers: FourSepulchersData,
    /// Pet templates (collar → npc, food, hunger) — see [`pet_data::PetData`].
    pub pet_data: pet_data::PetData,
    /// Per-template AI skill buckets — see [`NpcAiSkillIndex`].
    pub npc_ai_skills: NpcAiSkillIndex,
    pub spawn_data: SpawnData,
    pub hit_condition_bonus: HitConditionBonusData,
    /// `KarmaLossData` — the per-level divisor `Formulas.calculateKarmaLost` reads.
    pub karma: KarmaLossData,
    /// `EnchantItemHPBonusData` — the max-HP an enchanted armour piece adds.
    pub enchant_hp_bonus: EnchantHpBonusData,
    /// `EnsoulData` — soul crystal options, stones and fees.
    pub ensoul: EnsoulData,
    /// `ElementalAttributeData.xml` — the attribute stones and crystals.
    pub elemental_items: elemental_attribute_data::ElementalAttributeData,
    pub mentor_coins: mentor_coins::MentorCoins,
    pub combination_items: combination_items::CombinationItemsData,
    pub alchemy: alchemy_data::AlchemyData,
    pub monster_book: monster_book::MonsterBook,
    /// `AppearanceItemData` — the appearance stones.
    pub appearance: appearance_data::AppearanceData,
    /// `ItemCrystallizationData` — what crystallizing an item yields.
    pub item_crystallization: item_crystallization::ItemCrystallizationData,
    /// `ClanLevelData` — the reputation each clan level costs, and the member
    /// caps per level.
    pub clan_levels: clan_level_data::ClanLevelData,
    /// `ClanMasteryData` — the clan mastery tree.
    pub clan_masteries: clan_mastery_data::ClanMasteryData,
    /// `ClanShopData` — the clan shop's products.
    pub clan_shop: clan_shop_data::ClanShopData,
    pub daily_missions: daily_mission_data::DailyMissionData,
    /// `AgathionData` — the skills a worn agathion charm grants.
    pub agathions: AgathionData,
    pub experience_loss: ExperienceLossData,
    pub map_region: MapRegionData,
    pub zone_data: ZoneData,
    pub door_data: DoorData,
    pub static_object_data: StaticObjectData,
    /// `ShuttleData` — the lifts of Magmeld and Cruma Tower.
    pub shuttles: shuttle_data::ShuttleData,
    /// `FenceData` — the fences standing from the start.
    pub fences: fence_data::FenceData,
    /// `PetSkillData` — what a servitor can be ordered to use.
    pub pet_skills: pet_skill_data::PetSkillData,
    pub buy_lists: BuyListData,
    /// Multisell exchange lists (`data/multisell/*`, incl. the custom CB shop
    /// lists), see [`MultisellData`].
    pub multisells: MultisellData,

    /// Instance templates (`data/instances/**/*.xml`), see [`instance_data`].
    pub instance_templates: instance_data::InstanceData,
    /// Item-auction auctioneer instances (`ItemAuctions.xml`, empty on this
    /// dist), see [`item_auction_data::ItemAuctionData`].
    pub item_auctions: item_auction_data::ItemAuctionData,
    /// Community-board scheme buffer available-buff table (`_availableBuffs`),
    /// see [`SchemeBufferData`].
    pub scheme_buffer: SchemeBufferData,
    pub hennas: HennaData,
    /// The castle-manor seed catalogue (`Seeds.xml`), see [`manor_data::ManorData`].
    pub manor: manor_data::ManorData,
    pub recipes: RecipeData,
    /// NPC walking routes (`Routes.xml`), see [`RouteData`].
    pub routes: RouteData,
    /// `SayuneData.xml` — the Sayune jump maps, see [`sayune_data::SayuneData`].
    pub sayune: sayune_data::SayuneData,
    pub categories: CategoryData,
    /// `classList.xml`, the class display names.
    pub class_list: class_list_data::ClassListData,
    pub cursed_weapons: CursedWeaponData,
    /// Control/flame tower spawns per castle, from `Siege.ini`.
    pub siege_towers: std::collections::HashMap<i32, Vec<crate::model::siege::SiegeSpawn>>,
    /// Per castle, each flame tower's trap zone ids (`Siege.ini`), by tower index.
    pub flame_tower_zones: std::collections::HashMap<i32, Vec<Vec<i32>>>,
    /// `Siege.ini`'s scalar settings: the caps, the clan level, the length.
    pub siege_settings: siege_data::SiegeSettings,
    /// The weekly per-castle siege calendar (`config/SiegeSchedule.xml`).
    pub siege_schedule: std::collections::HashMap<i32, siege_data::SiegeScheduleEntry>,
    /// Residence respawn points per castle and fortress, from `castle_hall.xml`
    /// and `fortress_hall.xml` — where defenders respawn.
    pub residence_restart_points:
        std::collections::HashMap<i32, castle_zone_data::CastleRespawnPoints>,
    /// `config/FortSiege.ini`: the fortress siege settings, commanders and
    /// combat flags.
    pub fort_siege: fort_data::FortSiegeData,
    /// The 48 clan-hall definitions (`data/residences/clanHalls/**`), keyed by id.
    /// Static defs only; ownership is overlaid onto `World::clan_halls` at boot.
    pub clan_halls: std::collections::HashMap<i32, crate::model::clan_hall::ClanHall>,
    /// Mercenary posting tickets per castle (`data/residences/castles/*.xml`
    /// `<siegeGuards>`) — read by `ItemAction`'s pickup refusal.
    pub castle_siege_guards: castle_siege_guards::CastleSiegeGuards,
    /// The clan-hall function upgrade catalogue (`data/ResidenceFunctions.xml`).
    pub residence_functions: residence_function_data::ResidenceFunctionData,
    /// Gatekeeper teleport lists (G15.5), see [`TeleporterData`].
    pub teleporters: TeleporterData,
    pub transforms: TransformData,
    pub armor_sets: armor_set_data::ArmorSetData,
    /// Enchant chance engine (rate groups + branded scrolls), see [`EnchantData`].
    pub enchant: EnchantData,
    /// Skill-enchant cost table — see [`EnchantSkillGroups`].
    pub enchant_skill_groups: EnchantSkillGroups,
    /// Augmentation roll engine (life stone → option pair + fees), see
    /// [`VariationData`].
    pub variations: VariationData,
    /// Augment option bonuses (`data/stats/augmentation/options`).
    pub options: OptionData,
    /// GM access-level table + per-command access rights (G13).
    pub admin: AdminData,
    /// Stat ceilings + run-speed boost, from `Player.ini` (see [`CombatCaps`]).
    pub combat_caps: CombatCaps,
    /// GM login-state / hero-aura settings, from `General.ini` (see [`GmSettings`]).
    pub gm: GmSettings,
    /// `SkillCheckEnable`/`Remove`/`GM`, from `General.ini` (see
    /// [`SkillCheckSettings`]).
    pub skill_check: SkillCheckSettings,
    /// `General.ini`'s `DefaultAccessLevel` — carried here for the same reason
    /// as [`SkillCheckSettings`]: `Player::from_char` applies it and sees only
    /// `&GameData`.
    pub default_access_level: i32,
    /// Datapack root prefix (`""` when running from `dist/game`) — the prefix
    /// of every `HtmCache` key (`{root}data/html/…`) and of the reloaders'
    /// paths.
    pub root: String,
}

/// The handful of `Player.ini` values the *datapack loaders* need, so they
/// travel as one named argument rather than a growing positional list.
///
/// `Default` is this dist's shipped pair, which is what the test fixtures use —
/// `data::dist`'s snapshot macro needs a one-argument `load_from`, so the
/// cached snapshot is always the shipped configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataOptions {
    /// `MaximumPlayerLevel` **as Java stores it** (the ini value + 1) — the
    /// ceiling `ExperienceData` clamps its own `maxLevel + 1` to, and stops
    /// loading rows above.
    pub maximum_player_level: i32,
    /// `CorrectPrices` — the shop price floor, applied while the buy lists and
    /// multisells parse (Java does it in both loaders).
    pub correct_prices: bool,
    /// The `General.ini` `Custom*Load` family — whether each loader also reads
    /// its `custom/` subdirectory. **All True on this dist**, and each is a
    /// separate key in Java because the directories are independent.
    pub custom_npc_data: bool,
    pub custom_skills_load: bool,
    pub custom_items_load: bool,
    pub custom_multisell_load: bool,
    pub custom_buylist_load: bool,
}

impl Default for DataOptions {
    fn default() -> Self {
        Self {
            maximum_player_level: experience::DIST_PLAYER_MAXIMUM_LEVEL,
            correct_prices: true,
            // The dist's values, so the cached test snapshot is the shipped
            // datapack — including the custom NPCs the TvT manager needs.
            custom_npc_data: true,
            custom_skills_load: true,
            custom_items_load: true,
            custom_multisell_load: true,
            custom_buylist_load: true,
        }
    }
}

impl GameData {
    /// The datapack with the default [`DataOptions`]. The test fixtures go
    /// through here (`data::dist`'s snapshot macro needs a one-argument
    /// `load_from`); the server calls [`Self::load_from_with`] with the config.
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, DataOptions::default())
    }

    pub fn load_from_with(file_path: &str, opts: DataOptions) -> Self {
        let DataOptions {
            maximum_player_level,
            correct_prices,
            custom_npc_data,
            custom_skills_load,
            custom_items_load,
            custom_multisell_load,
            custom_buylist_load,
        } = opts;
        // Buy lists read item reference prices (`CorrectPrices`), so items
        // load first.
        let mut item_data = ItemData::load_from_with(file_path, custom_items_load);
        // `EnchantItemOptionsData` checks each option id against `OptionData`.
        let options = OptionData::load_from(file_path);
        enchant_item_options::attach(file_path, &mut item_data, &options);
        let buy_lists =
            BuyListData::load_from(file_path, &item_data, custom_buylist_load, correct_prices);
        let multisells =
            MultisellData::load_from(file_path, &item_data, custom_multisell_load, correct_prices);
        let appearance = appearance_data::AppearanceData::load_from(file_path, &item_data);
        let item_crystallization =
            item_crystallization::ItemCrystallizationData::load_from(file_path, &item_data);
        let clan_shop = clan_shop_data::ClanShopData::load_from(file_path, &item_data);
        let instance_templates = instance_data::InstanceData::load_from(file_path);
        let item_auctions = item_auction_data::ItemAuctionData::load_from(file_path);
        // The NPC AI skill index buckets each template's *active* skills by
        // what the AI would use them for, so it needs both loaders done first
        // (Java does the same bucketing inline at the end of `NpcData.parse`).
        let skill_data = SkillData::load_from_with(file_path, custom_skills_load);
        item_data.give_handlerless_escape_scrolls_item_skills(&skill_data);
        let npc_data = NpcData::load_from_with(file_path, custom_npc_data);
        let cubic_data = CubicData::load_from(file_path);
        let agathions = AgathionData::load_from(file_path, &item_data, &skill_data);
        let elemental_items =
            elemental_attribute_data::ElementalAttributeData::load_from(file_path, &item_data);
        let mentor_coins = mentor_coins::MentorCoins::load_from(file_path);
        let combination_items = combination_items::CombinationItemsData::load_from(file_path);
        let clan_masteries = clan_mastery_data::ClanMasteryData::load_from(file_path, &skill_data);
        let fishing_data = FishingData::load_from(file_path);
        let four_sepulchers = FourSepulchersData::load_from(file_path);
        let npc_ai_skills = NpcAiSkillIndex::build(&npc_data, &skill_data);
        let pet_skills = pet_skill_data::PetSkillData::load_from(file_path, &skill_data);
        // Player templates size their level tables by `ExperienceData.getMaxLevel()`.
        let experience = ExperienceData::load_from_with(file_path, maximum_player_level);
        let player_templates = PlayerTemplateData::load_from_with(file_path, experience.max_level);
        let mut data = Self {
            root: file_path.to_string(),
            experience,
            player_templates,
            skill_trees: SkillTreeData::load_from(file_path),
            sell_buff_data: sell_buff_data::SellBuffData::load_from(file_path),
            beauty_shop: beauty_shop::BeautyShopData::load_from(file_path),
            seed_of_destruction: seed_of_destruction::SeedOfDestructionData::load_from(file_path),
            pledge_skill_trees: PledgeSkillTreeData::load_from(file_path),
            stat_bonus: StatBonus::load_from(file_path),
            action_data: ActionData::load_from(file_path),
            item_data,
            initial_equipment: InitialEquipmentData::load_from(file_path),
            initial_shortcuts: InitialShortcutData::load_from(file_path),
            skill_data,
            npc_data,
            cubic_data,
            fishing_data,
            arena_events: arena_events::ArenaEventsData::load_from(file_path),
            four_sepulchers,
            pet_data: pet_data::PetData::load_from(file_path),
            npc_ai_skills,
            spawn_data: SpawnData::load_from(file_path),
            hit_condition_bonus: HitConditionBonusData::load_from(file_path),
            karma: KarmaLossData::load_from_with(file_path, maximum_player_level),
            enchant_hp_bonus: EnchantHpBonusData::load_from(file_path),
            ensoul: EnsoulData::load_from(file_path),
            elemental_items,
            mentor_coins,
            combination_items,
            alchemy: alchemy_data::AlchemyData::load_from(file_path),
            monster_book: monster_book::MonsterBook::load_from(file_path),
            appearance,
            item_crystallization,
            clan_levels: clan_level_data::ClanLevelData::load_from(file_path),
            clan_masteries,
            clan_shop,
            daily_missions: daily_mission_data::DailyMissionData::load_from(file_path),
            agathions,
            experience_loss: ExperienceLossData::load_from_with(file_path, maximum_player_level),
            map_region: MapRegionData::load_from(file_path),
            zone_data: ZoneData::load_from(file_path),
            door_data: DoorData::load_from(file_path),
            static_object_data: StaticObjectData::load_from(file_path),
            shuttles: shuttle_data::ShuttleData::load_from(file_path),
            fences: fence_data::FenceData::load_from(file_path),
            pet_skills,
            buy_lists,
            multisells,
            instance_templates,
            item_auctions,
            scheme_buffer: SchemeBufferData::load_from(file_path),
            hennas: HennaData::load_from(file_path),
            manor: manor_data::ManorData::load_from(file_path),
            recipes: RecipeData::load_from(file_path),
            routes: RouteData::load_from(file_path),
            sayune: sayune_data::SayuneData::load_from(file_path),
            categories: CategoryData::load_from(file_path),
            class_list: class_list_data::ClassListData::load_from(file_path),
            cursed_weapons: CursedWeaponData::load_from(file_path),
            siege_towers: siege_data::load_siege_towers(file_path),
            flame_tower_zones: siege_data::load_flame_tower_zones(file_path),
            siege_settings: siege_data::SiegeSettings::load_from(file_path),
            siege_schedule: siege_data::load_siege_schedule(file_path),
            residence_restart_points: castle_zone_data::load_residence_restart_points(file_path),
            fort_siege: fort_data::FortSiegeData::load_from(file_path),
            clan_halls: clan_hall_data::load_clan_halls(file_path),
            castle_siege_guards: castle_siege_guards::CastleSiegeGuards::load_from(file_path),
            residence_functions: residence_function_data::ResidenceFunctionData::load_from(
                file_path,
            ),
            teleporters: TeleporterData::load_from(file_path),
            transforms: TransformData::load_from(file_path),
            armor_sets: armor_set_data::ArmorSetData::load_from(file_path),
            enchant: EnchantData::load_from(file_path),
            enchant_skill_groups: EnchantSkillGroups::load_from(file_path),
            variations: VariationData::load_checked(file_path, &options),
            options,
            admin: AdminData::load_from(file_path),
            // Overwritten from the parsed `CharacterConfig` at boot (`main.rs`);
            // the default is this dist's Player.ini values.
            combat_caps: CombatCaps::default(),
            // Overwritten from the parsed `GeneralConfig` at boot (`main.rs`).
            gm: GmSettings::default(),
            skill_check: SkillCheckSettings::default(),
            default_access_level: 0,
        };
        // Deferred to here, not `SkillData::load_from`: separating a parser gap
        // that touches a skill a player can learn from one that only touches
        // later-chronicle datapack content needs the skill trees, and this is
        // the first point at which they exist.
        let learnable = data.skill_trees.all_learnable_skill_ids();
        skill_data::parse::log_gaps(data.skill_data.gaps(), &learnable);
        // A transform skill a tree can also teach is a learned skill too, not
        // one to filter out of saves (`TransformData::forget_learnable`).
        data.transforms.forget_learnable(&learnable);
        // `ClanHallData`'s `<doorlist>`: `DoorData.getDoor(id) == null` is
        // skipped, so a hall lists only doors that exist.
        let doors = &data.door_data;
        for hall in data.clan_halls.values_mut() {
            hall.doors.retain(|&id| doors.get(id).is_some());
        }
        data
    }
    pub fn load() -> Self {
        Self::load_from("")
    }

    /// Empty data bundle for tests that don't exercise the loaders.
    #[doc(hidden)]
    #[cfg(test)]
    pub fn for_test() -> Self {
        Self {
            root: String::new(),
            experience: ExperienceData::empty(),
            player_templates: PlayerTemplateData::empty(),
            skill_trees: SkillTreeData::empty(),
            sell_buff_data: sell_buff_data::SellBuffData::default(),
            beauty_shop: beauty_shop::BeautyShopData::default(),
            seed_of_destruction: Default::default(),
            pledge_skill_trees: PledgeSkillTreeData::empty(),
            stat_bonus: StatBonus::empty(),
            action_data: ActionData::empty(),
            item_data: ItemData::empty(),
            initial_equipment: InitialEquipmentData::empty(),
            initial_shortcuts: InitialShortcutData::empty(),
            skill_data: SkillData::empty(),
            npc_data: NpcData::empty(),
            cubic_data: CubicData::empty(),
            fishing_data: FishingData::empty(),
            arena_events: Default::default(),
            four_sepulchers: FourSepulchersData::empty(),
            pet_data: Default::default(),
            npc_ai_skills: NpcAiSkillIndex::default(),
            spawn_data: SpawnData::empty(),
            hit_condition_bonus: HitConditionBonusData::default(),
            karma: KarmaLossData::empty(),
            enchant_hp_bonus: EnchantHpBonusData::empty(),
            ensoul: EnsoulData::empty(),
            elemental_items: Default::default(),
            mentor_coins: Default::default(),
            combination_items: Default::default(),
            alchemy: Default::default(),
            monster_book: Default::default(),
            appearance: Default::default(),
            item_crystallization: Default::default(),
            // Loaded, not empty: every clan-join path reads the member caps,
            // and a zero cap would refuse every invite (the file is 16 rows).
            clan_levels: clan_level_data::ClanLevelData::load_from(DIST_GAME),
            clan_masteries: Default::default(),
            clan_shop: Default::default(),
            daily_missions: Default::default(),
            agathions: AgathionData::empty(),
            experience_loss: ExperienceLossData::empty(),
            map_region: MapRegionData::empty(),
            zone_data: ZoneData::empty(),
            door_data: DoorData::empty(),
            static_object_data: StaticObjectData::empty(),
            shuttles: Default::default(),
            fences: Default::default(),
            pet_skills: Default::default(),
            buy_lists: BuyListData::empty(),
            multisells: MultisellData::empty(),
            instance_templates: instance_data::InstanceData::empty(),
            item_auctions: item_auction_data::ItemAuctionData::empty(),
            scheme_buffer: SchemeBufferData::default(),
            hennas: HennaData::empty(),
            manor: manor_data::ManorData::empty(),
            recipes: RecipeData::empty(),
            routes: RouteData::default(),
            sayune: sayune_data::SayuneData::default(),
            categories: CategoryData::empty(),
            class_list: Default::default(),
            cursed_weapons: CursedWeaponData::empty(),
            siege_towers: std::collections::HashMap::new(),
            flame_tower_zones: std::collections::HashMap::new(),
            siege_settings: siege_data::SiegeSettings::default(),
            siege_schedule: std::collections::HashMap::new(),
            residence_restart_points: std::collections::HashMap::new(),
            fort_siege: fort_data::FortSiegeData::default(),
            clan_halls: std::collections::HashMap::new(),
            castle_siege_guards: castle_siege_guards::CastleSiegeGuards::empty(),
            residence_functions: residence_function_data::ResidenceFunctionData::default(),
            teleporters: TeleporterData::empty(),
            transforms: TransformData::empty(),
            armor_sets: armor_set_data::ArmorSetData::empty(),
            enchant: EnchantData::for_test(),
            enchant_skill_groups: EnchantSkillGroups::empty(),
            variations: VariationData::empty(),
            options: OptionData::empty(),
            admin: AdminData::empty(),
            combat_caps: CombatCaps::default(),
            gm: GmSettings::default(),
            skill_check: SkillCheckSettings::default(),
            default_access_level: 0,
        }
    }
}
