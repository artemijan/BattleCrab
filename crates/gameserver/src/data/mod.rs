//! Static data loaders — ports of `data/xml/*`, reading the existing
//! `dist/game/data` XML. Added per milestone; G3 covers the character-creation
//! set (experience table + player templates).

pub mod action_data;
pub mod aden_lab_data;
pub mod admin_data;
pub mod agathion_data;
pub mod appearance_data;
pub mod armor_set_data;
pub mod attendance_reward_data;
pub mod beauty_shop_data;
pub mod buy_list_data;
pub mod castle_siege_guards;
pub mod castle_zone_data;
pub mod category_data;
pub mod character_styles_data;
pub mod clan_hall_data;
pub mod clan_level_data;
pub mod clan_reward_data;
pub mod class_change_data;
pub mod class_list_data;
pub(crate) mod client_string_ids;
pub mod collection_data;
pub mod combination_items_data;
pub mod cubic_data;
pub mod cursed_weapon_data;
pub mod daily_mission_data;
/// The real datapack, loaded once per test process — the fixture every test
/// that wants dist content should go through.
#[cfg(test)]
pub(crate) mod dist;
pub mod door_data;
pub mod dynamic_exp_rate_data;
pub mod elemental_spirit_data;
pub mod enchant_challenge_data;
pub mod enchant_data;
pub mod enchant_hp_bonus;
pub mod enchant_item_options_data;
pub mod enchant_skill_groups;
pub mod ensoul_data;
pub mod equipment_upgrade_data;
pub mod equipment_upgrade_normal_data;
pub mod experience;
pub mod experience_loss_data;
pub mod fake_player_data;
pub mod fence_data;
pub mod fishing_data;
pub mod henna_combination_data;
pub mod henna_data;
pub mod henna_potential_data;
pub mod hit_condition_bonus;
pub mod htm_cache;
pub mod hunt_pass_data;
pub mod initial_equipment;
pub mod initial_shortcut;
pub mod instance_data;
pub mod item_auction_data;
pub mod item_cond;
pub mod item_data;
pub mod karma_loss_data;
pub mod limit_shop_data;
pub mod localisation;
pub mod lucky_game_data;
pub mod mable_game_data;
pub mod magic_lamp_data;
pub mod manor_data;
pub mod map_region;
pub mod mission_level;
pub mod multisell_data;
pub mod new_quest_data;
pub mod npc_ai_skills;
pub mod npc_data;
pub mod option_data;
pub mod pet_acquire_list;
pub mod pet_data;
pub mod pet_extract_data;
pub mod pet_skill_data;
pub mod pet_type_data;
pub mod player_template;
pub mod pledge_skill_tree;
pub mod prime_shop_data;
pub mod raid_drop_announce_data;
pub mod random_craft_data;
pub mod recipe_data;
pub mod relic_coupon_data;
pub mod relic_data;
pub mod residence_function_data;
pub mod route_data;
pub mod sayune_data;
pub mod scheme_buffer;
pub mod secondary_auth_data;
pub mod sell_buff_data;
pub mod shuttle_data;
pub mod siege_data;
pub mod skill_data;
pub mod skill_enchant_data;
pub mod skill_expr;
pub mod skill_tree;
/// The test fixtures' binary cache of the parsed catalogues. Test-only: the
/// server parses the datapack it was pointed at, every boot.
#[cfg(test)]
pub(crate) mod snapshot;
pub mod spawn_data;
pub mod stat_bonus;
pub mod static_object_data;
pub mod subjugation_data;
pub mod teleport_list_data;
pub mod teleporter_data;
pub mod timed_hunting_zone_data;
pub mod transform_data;
pub mod variation_data;
pub mod vip_data;
pub mod xml;
pub mod zone_data;

pub use action_data::ActionData;
pub use admin_data::AdminData;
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
    /// `AgathionData.xml` — see [`agathion_data`].
    pub agathions: agathion_data::AgathionData,
    pub fishing_data: FishingData,
    /// Pet templates (collar → npc, food, hunger) — see [`pet_data::PetData`].
    pub pet_data: pet_data::PetData,
    /// Essence pet names and evolve stat skills — see [`pet_type_data`].
    pub pet_types: pet_type_data::PetTypeData,
    /// Essence pet skill window — see [`pet_acquire_list`].
    pub pet_acquire_list: pet_acquire_list::PetAcquireList,
    /// Essence pet extraction — see [`pet_extract_data`].
    pub pet_extract: pet_extract_data::PetExtractData,
    /// The summons' orderable skills — see [`pet_skill_data`].
    pub pet_skills: pet_skill_data::PetSkillData,
    /// The raid drops announced to all — see [`raid_drop_announce_data`].
    pub raid_drop_announce: raid_drop_announce_data::RaidDropAnnounceData,
    /// The per-level exp/sp rates — see [`dynamic_exp_rate_data`].
    pub dynamic_exp_rates: dynamic_exp_rate_data::DynamicExpRateData,
    /// The options worn items give per enchant level — see
    /// [`enchant_item_options_data`].
    pub enchant_item_options: enchant_item_options_data::EnchantItemOptionsData,
    /// Essence mission level seasons — see [`mission_level`].
    pub mission_level: mission_level::MissionLevelData,
    /// The Season Pass rewards — see [`hunt_pass_data`].
    pub hunt_pass: hunt_pass_data::HuntPassData,
    /// The VIP tiers — see [`vip_data`].
    pub vip: vip_data::VipData,
    /// The magic lamp rewards — see [`magic_lamp_data`].
    pub magic_lamp: magic_lamp_data::MagicLampData,
    /// The fortune-reading game's rewards — see [`lucky_game_data`].
    pub lucky_game: lucky_game_data::LuckyGameData,
    /// The attendance check's rewards — see [`attendance_reward_data`].
    pub attendance_rewards: attendance_reward_data::AttendanceRewardData,
    /// The mable board game — see [`mable_game_data`].
    pub mable_game: mable_game_data::MableGameData,
    /// Essence daily missions — see [`daily_mission_data`].
    pub daily_missions: daily_mission_data::DailyMissionData,
    /// Essence time-limited hunting zones — see [`timed_hunting_zone_data`].
    pub timed_hunting_zones: timed_hunting_zone_data::TimedHuntingZoneData,
    /// Class display names — see [`class_list_data`].
    pub class_list: class_list_data::ClassListData,
    /// The L-Coin store, special craft and clan shop — see [`limit_shop_data`].
    pub limit_shop: limit_shop_data::LimitShopData,
    /// The prime shop — see [`prime_shop_data`].
    pub prime_shop: prime_shop_data::PrimeShopData,
    /// The appearance stones — see [`appearance_data`].
    pub appearance: appearance_data::AppearanceData,
    /// The beauty shop — see [`beauty_shop_data`].
    pub beauty_shop: beauty_shop_data::BeautyShopData,
    /// The character styles — see [`character_styles_data`].
    pub character_styles: character_styles_data::CharacterStylesData,
    /// The compound pairs — see [`combination_items_data`].
    pub combination_items: combination_items_data::CombinationItemsData,
    /// The upgrade window's recipes — see [`equipment_upgrade_data`].
    pub equipment_upgrade: equipment_upgrade_data::EquipmentUpgradeData,
    /// The normal upgrade window's recipes — see
    /// [`equipment_upgrade_normal_data`].
    pub equipment_upgrade_normal: equipment_upgrade_normal_data::EquipmentUpgradeNormalData,
    /// The second password settings — see [`secondary_auth_data`].
    pub secondary_auth: secondary_auth_data::SecondaryAuthData,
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
    pub experience_loss: ExperienceLossData,
    pub map_region: MapRegionData,
    pub zone_data: ZoneData,
    pub door_data: DoorData,
    pub static_object_data: StaticObjectData,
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
    /// `FakePlayerChatManager.MESSAGES` — empty unless `EnableFakePlayers`
    /// and `FakePlayerChat`.
    pub fake_player_chat: fake_player_data::FakePlayerChatData,
    pub categories: CategoryData,
    /// `ai/others/ClassChange/config.xml` — the class-change coupon ids.
    pub class_change: class_change_data::ClassChangeData,
    /// `data/ClanLevelData.xml` — the clan exp each level starts at.
    pub clan_levels: clan_level_data::ClanLevelData,
    /// `config/ClanReward.xml` — the clan bonus levels.
    pub clan_rewards: clan_reward_data::ClanRewardData,
    /// `data/TeleportListData.xml` — the client teleport window's places.
    pub teleport_list: teleport_list_data::TeleportListData,
    /// `data/RaidTeleportListData.xml` — the raid window's places, by boss id.
    pub raid_teleport_list: teleport_list_data::TeleportListData,
    /// `data/NewQuestData.xml` — the Essence quest window's table.
    pub new_quests: new_quest_data::NewQuestData,
    /// `CollectionData.xml`, the collection ids per tab.
    pub collections: collection_data::CollectionData,
    /// `RelicData.xml` and `RelicCollectionData.xml` — see [`relic_data`].
    pub relics: relic_data::RelicData,
    /// `RelicCouponData.xml` — see [`relic_coupon_data`].
    pub relic_coupons: relic_coupon_data::RelicCouponData,
    /// `AdenLaboratoryData.xml` — see [`aden_lab_data`].
    pub aden_lab: aden_lab_data::AdenLabData,
    /// `RandomCraftExtractData.xml` and `RandomCraftRewardData.xml` — see
    /// [`random_craft_data`].
    pub random_craft: random_craft_data::RandomCraftData,
    /// The purges and their key gacha — see [`subjugation_data`].
    pub subjugation: subjugation_data::SubjugationData,
    /// The enchant challenge points — see [`enchant_challenge_data`].
    pub enchant_challenge: enchant_challenge_data::EnchantChallengeData,
    /// The dye potentials — see [`henna_potential_data`].
    pub henna_potential: henna_potential_data::HennaPotentialData,
    /// The dye compositions — see [`henna_combination_data`].
    pub henna_combination: henna_combination_data::HennaCombinationData,
    /// The elemental spirits — see [`elemental_spirit_data`].
    pub elemental_spirits: elemental_spirit_data::ElementalSpiritData,
    pub cursed_weapons: CursedWeaponData,
    /// Control/flame tower spawns per castle, from `Siege.ini`.
    pub siege_towers: std::collections::HashMap<i32, Vec<crate::model::siege::SiegeSpawn>>,
    /// The weekly per-castle siege calendar (`config/SiegeSchedule.xml`).
    pub siege_schedule: std::collections::HashMap<i32, siege_data::SiegeScheduleEntry>,
    /// Castle residence respawn points per castle, from `castle_hall.xml` — where
    /// defenders respawn while the control towers stand.
    pub castle_restart_points:
        std::collections::HashMap<i32, castle_zone_data::CastleRespawnPoints>,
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
    /// Essence's star skill enchant — see
    /// [`skill_enchant_data::SkillEnchantData`].
    pub skill_enchant: skill_enchant_data::SkillEnchantData,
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
    /// `RelicSystemEnabled`: the relic data loads only with it.
    pub relic_system_enabled: bool,
    /// `AdenLabEnabled`: the laboratory data loads only with it.
    pub aden_lab_enabled: bool,
    /// `EnabledHuntPass`: the Season Pass rewards load only with it.
    pub hunt_pass_enabled: bool,
    /// `VipEnabled`: the VIP tiers load only with it.
    pub vip_enabled: bool,
    /// `EnableAttendanceRewards`: the attendance rewards load only with it.
    pub attendance_enabled: bool,
    /// `DropRandomCraftMaterials`: off, the NPC drop lists lose the random
    /// craft materials.
    pub drop_random_craft_materials: bool,
    /// `EnableFakePlayers`: off, the `<fakePlayer>` templates do not load.
    pub fake_players_enabled: bool,
    /// `FakePlayerChat`: the whisper answers load only with it (and the
    /// above).
    pub fake_player_chat: bool,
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
            relic_system_enabled: true,
            aden_lab_enabled: true,
            // Off in the dist, but the fixtures want the rewards.
            hunt_pass_enabled: true,
            // Off in the dist, but the fixtures want the tiers.
            vip_enabled: true,
            // Off in the dist, but the fixtures want the rewards.
            attendance_enabled: true,
            drop_random_craft_materials: true,
            // Off in the dist, but the fixtures want Evi and her answers.
            fake_players_enabled: true,
            fake_player_chat: true,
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
            relic_system_enabled,
            aden_lab_enabled,
            hunt_pass_enabled,
            vip_enabled,
            attendance_enabled,
            drop_random_craft_materials,
            fake_players_enabled,
            fake_player_chat,
        } = opts;
        // Buy lists read item reference prices (`CorrectPrices`), so items
        // load first.
        let item_data = ItemData::load_from_with(file_path, custom_items_load);
        let buy_lists =
            BuyListData::load_from(file_path, &item_data, custom_buylist_load, correct_prices);
        // Multisell products cap their enchant at the enchant groups' maxima,
        // so the enchant data loads before them.
        let enchant = EnchantData::load_from(file_path);
        let multisells = MultisellData::load_from(
            file_path,
            &item_data,
            &enchant,
            custom_multisell_load,
            correct_prices,
        );
        let instance_templates = instance_data::InstanceData::load_from(file_path);
        let item_auctions = item_auction_data::ItemAuctionData::load_from(file_path);
        // The NPC AI skill index buckets each template's *active* skills by
        // what the AI would use them for, so it needs both loaders done first
        // (Java does the same bucketing inline at the end of `NpcData.parse`).
        let skill_data = SkillData::load_from_with(file_path, custom_skills_load);
        let mut npc_data =
            NpcData::load_from_with(file_path, custom_npc_data, fake_players_enabled);
        if !drop_random_craft_materials {
            npc_data.remove_random_craft_materials();
        }
        let cubic_data = CubicData::load_from(file_path);
        let agathions = agathion_data::AgathionData::load_from(file_path, &item_data, &skill_data);
        let pet_skills = pet_skill_data::PetSkillData::load_from(file_path, &skill_data);
        let options = OptionData::load_from(file_path);
        let enchant_item_options = enchant_item_options_data::EnchantItemOptionsData::load_from(
            file_path, &item_data, &options,
        );
        let raid_drop_announce =
            raid_drop_announce_data::RaidDropAnnounceData::load_from(file_path, &item_data);
        let fishing_data = FishingData::load_from(file_path);
        let mission_level = mission_level::MissionLevelData::load_from(file_path);
        let hunt_pass =
            hunt_pass_data::HuntPassData::load_from(file_path, hunt_pass_enabled, &item_data);
        let vip = vip_data::VipData::load_from(file_path, vip_enabled);
        let magic_lamp = magic_lamp_data::MagicLampData::load_from(file_path);
        let lucky_game = lucky_game_data::LuckyGameData::load_from(file_path);
        let attendance_rewards = attendance_reward_data::AttendanceRewardData::load_from(
            file_path,
            attendance_enabled,
            &item_data,
        );
        let mable_game = mable_game_data::MableGameData::load_from(file_path);
        let npc_ai_skills = NpcAiSkillIndex::build(&npc_data, &skill_data);
        // Player templates size their level tables by `ExperienceData.getMaxLevel()`.
        let experience = ExperienceData::load_from_with(file_path, maximum_player_level);
        let player_templates = PlayerTemplateData::load_from_with(file_path, experience.max_level);
        let max_level = i32::from(experience.max_level);
        // Java's `ReplaceSkillBySkill` constructor registers its pair while
        // `SkillData` builds the skills, so every pair is in by boot's end.
        let mut skill_enchant = skill_enchant_data::SkillEnchantData::load_from(file_path);
        for (old_id, new_id) in skill_data.replace_skill_pairs() {
            skill_enchant.add_replaced(old_id, new_id);
        }
        let limit_shop = limit_shop_data::LimitShopData::load_from(file_path, &item_data);
        let prime_shop = prime_shop_data::PrimeShopData::load_from(file_path, &item_data);
        let appearance = appearance_data::AppearanceData::load_from(file_path, &item_data);
        let beauty_shop = beauty_shop_data::BeautyShopData::load_from(file_path);
        let character_styles = character_styles_data::CharacterStylesData::load_from(file_path);
        let combination_items =
            combination_items_data::CombinationItemsData::load_from(file_path, &item_data);
        let equipment_upgrade =
            equipment_upgrade_data::EquipmentUpgradeData::load_from(file_path, &item_data);
        let equipment_upgrade_normal =
            equipment_upgrade_normal_data::EquipmentUpgradeNormalData::load_from(file_path);
        let collections = collection_data::CollectionData::load_from(file_path, &item_data);
        let relics = relic_data::RelicData::load_from(file_path, relic_system_enabled);
        let relic_coupons =
            relic_coupon_data::RelicCouponData::load_from(file_path, &item_data, &relics);
        let random_craft = random_craft_data::RandomCraftData::load_from(file_path, &item_data);
        let enchant_challenge =
            enchant_challenge_data::EnchantChallengeData::load_from(file_path, &item_data);
        let henna_potential =
            henna_potential_data::HennaPotentialData::load_from(file_path, &item_data);
        let data = Self {
            root: file_path.to_string(),
            experience,
            player_templates,
            skill_trees: SkillTreeData::load_from(file_path),
            sell_buff_data: sell_buff_data::SellBuffData::load_from(file_path),
            pledge_skill_trees: PledgeSkillTreeData::load_from(file_path),
            stat_bonus: StatBonus::load_from(file_path),
            action_data: ActionData::load_from(file_path),
            item_data,
            initial_equipment: InitialEquipmentData::load_from(file_path),
            initial_shortcuts: InitialShortcutData::load_from(file_path),
            skill_data,
            npc_data,
            cubic_data,
            agathions,
            fishing_data,
            pet_data: pet_data::PetData::load_from(file_path),
            pet_types: pet_type_data::PetTypeData::load_from(file_path),
            pet_acquire_list: pet_acquire_list::PetAcquireList::load_from(file_path),
            pet_extract: pet_extract_data::PetExtractData::load_from(file_path),
            pet_skills,
            raid_drop_announce,
            dynamic_exp_rates: dynamic_exp_rate_data::DynamicExpRateData::load_from(file_path),
            enchant_item_options,
            daily_missions: daily_mission_data::DailyMissionData::load_from(
                file_path,
                mission_level.current_season(),
            ),
            mission_level,
            hunt_pass,
            vip,
            magic_lamp,
            lucky_game,
            attendance_rewards,
            mable_game,
            timed_hunting_zones: timed_hunting_zone_data::TimedHuntingZoneData::load_from(
                file_path,
            ),
            class_list: class_list_data::ClassListData::load_from(file_path),
            limit_shop,
            prime_shop,
            appearance,
            beauty_shop,
            character_styles,
            combination_items,
            equipment_upgrade,
            equipment_upgrade_normal,
            secondary_auth: secondary_auth_data::SecondaryAuthData::load_from(file_path),
            npc_ai_skills,
            spawn_data: SpawnData::load_from(file_path),
            hit_condition_bonus: HitConditionBonusData::load_from(file_path),
            karma: KarmaLossData::load_from_with(file_path, maximum_player_level),
            enchant_hp_bonus: EnchantHpBonusData::load_from(file_path),
            ensoul: EnsoulData::load_from(file_path),
            experience_loss: ExperienceLossData::load_from_with(file_path, maximum_player_level),
            map_region: MapRegionData::load_from(file_path),
            zone_data: ZoneData::load_from(file_path),
            door_data: DoorData::load_from(file_path),
            static_object_data: StaticObjectData::load_from(file_path),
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
            fake_player_chat: fake_player_data::FakePlayerChatData::load_from(
                file_path,
                fake_players_enabled && fake_player_chat,
            ),
            categories: CategoryData::load_from(file_path),
            class_change: class_change_data::ClassChangeData::load_from(file_path),
            clan_levels: clan_level_data::ClanLevelData::load_from(file_path),
            clan_rewards: clan_reward_data::ClanRewardData::load_from(file_path),
            teleport_list: teleport_list_data::TeleportListData::load_from(file_path),
            raid_teleport_list: teleport_list_data::TeleportListData::load_raid_from(file_path),
            new_quests: new_quest_data::NewQuestData::load_from(file_path, max_level),
            collections,
            relic_coupons,
            aden_lab: aden_lab_data::AdenLabData::load_from(file_path, aden_lab_enabled),
            random_craft,
            relics,
            subjugation: subjugation_data::SubjugationData::load_from(file_path),
            enchant_challenge,
            henna_potential,
            henna_combination: henna_combination_data::HennaCombinationData::load_from(file_path),
            elemental_spirits: elemental_spirit_data::ElementalSpiritData::load_from(file_path),
            cursed_weapons: CursedWeaponData::load_from(file_path),
            siege_towers: siege_data::load_siege_towers(file_path),
            siege_schedule: siege_data::load_siege_schedule(file_path),
            castle_restart_points: castle_zone_data::load_castle_restart_points(file_path),
            clan_halls: clan_hall_data::load_clan_halls(file_path),
            castle_siege_guards: castle_siege_guards::CastleSiegeGuards::load_from(file_path),
            residence_functions: residence_function_data::ResidenceFunctionData::load_from(
                file_path,
            ),
            teleporters: TeleporterData::load_from(file_path),
            transforms: TransformData::load_from(file_path),
            armor_sets: armor_set_data::ArmorSetData::load_from(file_path),
            enchant,
            enchant_skill_groups: EnchantSkillGroups::load_from(file_path),
            skill_enchant,
            variations: VariationData::load_from(file_path),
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
        skill_data::parse::log_gaps(
            data.skill_data.gaps(),
            &data.skill_trees.all_learnable_skill_ids(),
        );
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
            pledge_skill_trees: PledgeSkillTreeData::empty(),
            stat_bonus: StatBonus::empty(),
            action_data: ActionData::empty(),
            item_data: ItemData::empty(),
            initial_equipment: InitialEquipmentData::empty(),
            initial_shortcuts: InitialShortcutData::empty(),
            skill_data: SkillData::empty(),
            npc_data: NpcData::empty(),
            cubic_data: CubicData::empty(),
            agathions: Default::default(),
            fishing_data: FishingData::empty(),
            pet_data: Default::default(),
            pet_types: Default::default(),
            pet_acquire_list: Default::default(),
            pet_extract: Default::default(),
            pet_skills: Default::default(),
            raid_drop_announce: Default::default(),
            dynamic_exp_rates: Default::default(),
            enchant_item_options: Default::default(),
            mission_level: Default::default(),
            hunt_pass: Default::default(),
            vip: Default::default(),
            magic_lamp: Default::default(),
            lucky_game: Default::default(),
            attendance_rewards: Default::default(),
            mable_game: Default::default(),
            daily_missions: Default::default(),
            timed_hunting_zones: Default::default(),
            class_list: Default::default(),
            limit_shop: Default::default(),
            prime_shop: Default::default(),
            appearance: Default::default(),
            beauty_shop: Default::default(),
            character_styles: Default::default(),
            combination_items: Default::default(),
            equipment_upgrade: Default::default(),
            equipment_upgrade_normal: Default::default(),
            secondary_auth: Default::default(),
            npc_ai_skills: NpcAiSkillIndex::default(),
            spawn_data: SpawnData::empty(),
            hit_condition_bonus: HitConditionBonusData::default(),
            karma: KarmaLossData::empty(),
            enchant_hp_bonus: EnchantHpBonusData::empty(),
            ensoul: EnsoulData::empty(),
            experience_loss: ExperienceLossData::empty(),
            map_region: MapRegionData::empty(),
            zone_data: ZoneData::empty(),
            door_data: DoorData::empty(),
            static_object_data: StaticObjectData::empty(),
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
            fake_player_chat: Default::default(),
            categories: CategoryData::empty(),
            class_change: class_change_data::ClassChangeData::default(),
            // Twelve lines of XML; clan exp means nothing without them.
            clan_levels: clan_level_data::ClanLevelData::load_from(DIST_GAME),
            clan_rewards: Default::default(),
            // Two short files the teleport windows read.
            teleport_list: teleport_list_data::TeleportListData::load_from(DIST_GAME),
            raid_teleport_list: teleport_list_data::TeleportListData::load_raid_from(DIST_GAME),
            new_quests: Default::default(),
            collections: Default::default(),
            relics: Default::default(),
            relic_coupons: Default::default(),
            aden_lab: Default::default(),
            random_craft: Default::default(),
            subjugation: Default::default(),
            enchant_challenge: Default::default(),
            henna_potential: Default::default(),
            henna_combination: Default::default(),
            elemental_spirits: Default::default(),
            cursed_weapons: CursedWeaponData::empty(),
            siege_towers: std::collections::HashMap::new(),
            siege_schedule: std::collections::HashMap::new(),
            castle_restart_points: std::collections::HashMap::new(),
            clan_halls: std::collections::HashMap::new(),
            castle_siege_guards: castle_siege_guards::CastleSiegeGuards::empty(),
            residence_functions: residence_function_data::ResidenceFunctionData::default(),
            teleporters: TeleporterData::empty(),
            transforms: TransformData::empty(),
            armor_sets: armor_set_data::ArmorSetData::empty(),
            enchant: EnchantData::empty(),
            enchant_skill_groups: EnchantSkillGroups::empty(),
            skill_enchant: skill_enchant_data::SkillEnchantData::empty(),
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
