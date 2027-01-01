use super::general::general_ini;
use rustc_hash::FxHashMap;

use crate::model::MAX_VITALITY_POINTS;
use commons::config::{PropertiesParser, list_entry};
use commons::number::ToNumber;

fn parse_hardin_removed_skills(raw: &str) -> FxHashMap<i32, Vec<i32>> {
    let mut out = FxHashMap::default();
    for row in raw.split(';') {
        let mut parts = row.split(',').map(str::trim);
        let read = |id: &str| list_entry("HardinRemovedSkills", id);
        let Some(class_id) = parts.next().and_then(read) else {
            continue;
        };
        out.insert(class_id, parts.filter_map(read).collect());
    }
    out
}

pub const CHARACTER_CONFIG_FILE: &str = "config/Player.ini";

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of Player.ini"
)]
pub struct CharacterConfig {
    pub castle_zone_fame_task_frequency: i32,
    /// 0 still arms the task and pays nothing.
    pub castle_zone_fame_acquire_points: i32,
    pub fame_for_dead_players: bool,
    pub enable_fame_system: bool,
    pub remove_castle_circlets: bool,
    pub delete_days: i32,
    /// The ini gives days; held in milliseconds.
    pub mentor_penalty_for_mentee_complete: i64,
    /// The ini gives days; held in milliseconds.
    pub mentor_penalty_for_mentee_leave: i64,
    pub starting_adena: i64,
    /// A negative value means no limit.
    pub max_adena: i64,
    pub warehouse_slots_clan: i32,
    pub alt_karma_player_can_use_warehouse: bool,
    pub freight_price: i32,
    pub freight_slots: i32,
    pub keyboard_movement: bool,
    pub restore_pet_on_reconnect: bool,
    pub restore_servitor_on_reconnect: bool,
    pub auto_loot: bool,
    pub auto_loot_raids: bool,
    pub disable_tutorial: bool,
    pub raid_loot_rights_interval: u64,
    pub raid_loot_rights_cc_size: i32,
    pub respawn_restore_cp: f64,
    pub respawn_restore_hp: f64,
    pub respawn_restore_mp: f64,
    pub max_pvtstore_buy_slots_dwarf: i32,
    pub max_pvtstore_buy_slots_other: i32,
    pub max_pvtstore_sell_slots_dwarf: i32,
    pub max_pvtstore_sell_slots_other: i32,
    pub alt_party_range: i32,
    pub player_delevel: bool,
    pub death_penalty_chance: i32,
    pub delevel_minimum: i32,
    pub random_respawn_in_town: bool,
    pub alt_party_max_members: usize,
    /// Seconds.
    pub party_invite_timeout_secs: i32,
    pub blow_rate_chance_limit: f64,
    pub alt_leave_party_leader: bool,
    pub enable_vitality: bool,
    pub starting_vitality_points: i32,
    pub petitioning_allowed: bool,
    pub max_petitions_per_player: i32,
    pub max_petitions_pending: i32,
    pub raidboss_use_vitality: bool,
    pub party_xp_cutoff_method: String,
    pub party_xp_cutoff_level: i32,
    pub party_xp_cutoff_percent: f64,
    pub party_xp_cutoff_gaps: Vec<(i32, i32)>,
    pub party_xp_cutoff_gap_percents: Vec<i32>,
    pub alt_weight_limit: f64,
    pub inventory_max_no_dwarf: i32,
    pub inventory_max_dwarf: i32,
    pub inventory_max_gm: i32,
    pub inventory_max_quest_items: i32,
    pub crafting_enabled: bool,
    pub dwarf_recipe_limit: i32,
    pub common_recipe_limit: i32,
    pub alt_sub_class_without_quests: bool,
    pub alt_dual_class_without_quest: bool,
    pub fee_delete_transfer_skills: i64,
    pub ability_points_reset_sp: i64,
    pub fee_delete_subclass_skills: i64,
    pub fee_delete_dualclass_skills: i64,
    /// Closed, a 4th class cannot awaken and may enchant its skills; those
    /// already awakened are not touched.
    pub awakening_enabled: bool,
    pub support_classes_enabled: bool,
    /// While one of these is off, what the player has of it stays as it is.
    pub monster_book_enabled: bool,
    pub factions_enabled: bool,
    pub hardin_enable_all_races: bool,
    pub hardin_enable_all_specs: bool,
    pub hardin_same_awaken_group: bool,
    pub hardin_retail_limitations: bool,
    pub hardin_enable_dual_class_checks: bool,
    pub hardin_enable_ertheias: bool,
    pub hardin_removed_skills: FxHashMap<i32, Vec<i32>>,
    pub auto_learn_skills: bool,
    pub auto_learn_skills_without_items: bool,
    pub auto_learn_divine_inspiration: bool,
    /// When false, Divine Inspiration costs neither its book nor SP, though the
    /// "enough SP" check still applies.
    pub divine_inspiration_sp_book_needed: bool,
    pub expertise_penalty: bool,
    pub decrease_skill_level: bool,
    /// In 100 ms game ticks (the ini gives minutes).
    pub character_data_store_interval_ticks: u64,
    pub run_spd_boost: f64,
    pub max_p_atk: f64,
    pub max_m_atk: f64,
    pub max_p_crit_rate: f64,
    pub max_m_crit_rate: f64,
    pub max_p_skill_crit_rate: f64,
    pub max_p_atk_speed: f64,
    pub max_m_atk_speed: f64,
    pub max_evasion: f64,
    pub max_run_speed: f64,
    pub max_run_speed_summon: f64,
    pub max_hp: f64,
    /// A negative value means unlimited.
    pub max_sp: i64,
    pub min_abnormal_state_success_rate: f64,
    pub max_abnormal_state_success_rate: f64,
    pub warehouse_slots_dwarf: i32,
    pub warehouse_slots_no_dwarf: i32,
    pub max_num_of_clans_in_ally: usize,
    pub clan_members_for_war: usize,
    pub max_buff_count: i32,
    pub max_subclass: i32,
    pub max_dance_count: i32,
    pub vampiric_attack_works_with_skills: bool,
    /// Read from PVP.ini, not Player.ini.
    pub vampiric_attack_affects_pvp: bool,
    /// The inverse of the HP one: MP vampirism works with skills by default and
    /// reaches melee only when this is on.
    pub mp_vampiric_attack_work_with_melee: bool,
    /// Read from PVP.ini.
    pub mp_vampiric_attack_affects_pvp: bool,
    pub player_reflect_percent_limit: f64,
    pub non_player_reflect_percent_limit: f64,
    pub dance_consume_additional_mp: bool,
    pub store_skill_cooltime: bool,
    pub alt_store_dances: bool,
    pub alt_store_toggles: bool,
    pub dance_cancel_buff: bool,
    pub max_free_teleport_level: i32,
    pub alt_karma_player_can_use_gk: bool,
    pub alt_karma_player_can_shop: bool,

    pub alt_karma_player_can_be_killed_in_peace_zone: bool,
    pub alt_karma_player_can_teleport: bool,
    pub alt_karma_player_can_trade: bool,
    /// Seconds. Not invulnerability for the player (the pet is invulnerable):
    /// aggressive monsters ignore them until their first action.
    pub player_spawn_protection: i32,
    /// Seconds of real invulnerability after a teleport.
    pub player_teleport_protection: i32,
    pub offset_on_teleport_enabled: bool,
    pub max_offset_on_teleport: i32,
    pub disconnect_after_death: bool,

    pub enchant_black_list: Vec<i32>,
    pub augmentation_black_list: Vec<i32>,
    pub disable_over_enchanting: bool,
    /// Scans the inventory on login, destroys over-enchanted items and punishes
    /// the owner. An accessory ceiling with no group takes the armour one.
    pub over_enchant_protection: bool,
    pub over_enchant_punishment: crate::model::punishment::IllegalActionPunishment,
    pub alt_allow_augment_pvp_items: bool,
    /// For an augmented item, tradeable, sellable and droppable follow this
    /// once the template's flag has passed.
    pub alt_allow_augment_trade: bool,
    pub alt_allow_augment_destroy: bool,

    pub alt_clan_join_days: i32,
    pub alt_clan_create_days: i32,
    pub alt_clan_dissolve_days: i32,
    pub alt_ally_join_days_when_leaved: i32,
    pub alt_ally_join_days_when_dismissed: i32,
    pub alt_accept_clan_days_when_dismissed: i32,
    pub alt_create_ally_days_when_dissolved: i32,
    /// On: the `CL_VIEW_WAREHOUSE` privilege may withdraw. Off: only the clan
    /// leader may.
    pub alt_members_can_withdraw_from_clan_wh: bool,
    pub alt_clan_leader_instant_activation: bool,
    pub alt_command_channel_friends: bool,
    pub life_crystal_needed: bool,

    /// With both cast and bow off, damage interrupts nothing.
    pub alt_game_cancel_cast: bool,
    pub alt_game_cancel_bow: bool,
    pub alt_game_stun_break: bool,
    pub fake_death_damage_stand: bool,
    /// The dist value `True ` has a trailing space and so reads as false.
    pub fake_death_untarget: bool,
    pub player_fake_death_up_protection: i32,
    /// Milliseconds per effect tick: a `ticks="N"` effect fires every N times
    /// this.
    pub effect_tick_ratio_ms: i64,
    pub enable_alter_skills: bool,
    /// Parsed, not wired: buffs are not classified as trigger buffs.
    pub triggered_buffs_max_amount: i32,

    pub armor_set_equip_active_skill_reuse_ms: i32,
    pub item_equip_active_skill_reuse_ms: i32,
    pub store_ui_settings: bool,
    pub show_intro_video: bool,
    pub enable_modify_skill_reuse: bool,
    pub skill_reuse_list: FxHashMap<i32, i32>,
    pub subclass_store_skill_cooltime: bool,
    pub summon_store_skill_cooltime: bool,
    pub store_recipe_shop_list: bool,

    pub starting_level: i32,
    pub starting_sp: i64,
    pub forbidden_names: Vec<String>,
    pub auto_loot_herbs: bool,
    pub auto_loot_item_ids: rustc_hash::FxHashSet<i32>,
    pub auto_loot_slot_limit: bool,

    /// The ini value plus one, so the highest reachable level is this minus
    /// one.
    pub maximum_player_level: i32,

    pub base_subclass_level: i32,
    pub max_subclass_level: i32,
    pub base_dualclass_level: i32,
    pub auto_learn_fs_skills: bool,
    pub allow_transform_without_quest: bool,

    /// 0 disables fame: every award is clamped to zero.
    pub max_personal_fame_points: i32,
    pub fortress_zone_fame_task_frequency: i32,
    pub fortress_zone_fame_acquire_points: i32,
    pub max_bonus_exp: f64,
    pub max_bonus_sp: f64,
    /// Milliseconds (the ini gives seconds).
    pub player_movement_block_time_ms: i32,
    pub silence_mode_exclude: bool,
    pub teleport_while_siege_in_progress: bool,
    pub unstuck_interval: i32,
    /// In 100 ms game ticks, 0 is off. Below about 60 s it spawns a slow client
    /// in early and desyncs.
    pub teleport_watchdog_timeout_ticks: u64,
    pub calculate_magic_success_by_skill_magic_level: bool,
    pub magic_failures: bool,
    /// Overrides `abnormalTime` at skill load. Toggles are exempt; enchanted
    /// levels (100-139) add the value to the base time.
    pub enable_modify_skill_duration: bool,
    pub skill_duration_list: FxHashMap<i32, i32>,
}

impl Default for CharacterConfig {
    fn default() -> Self {
        Self {
            castle_zone_fame_task_frequency: 300,
            castle_zone_fame_acquire_points: 125,
            fame_for_dead_players: true,
            enable_fame_system: true,
            remove_castle_circlets: true,
            delete_days: 1,
            mentor_penalty_for_mentee_complete: 86_400_000,
            mentor_penalty_for_mentee_leave: 2 * 86_400_000,
            starting_adena: 0,
            max_adena: 99_900_000_000,
            warehouse_slots_clan: 150,
            alt_karma_player_can_use_warehouse: true,
            freight_price: 1000,
            freight_slots: 200,
            keyboard_movement: true,
            restore_pet_on_reconnect: true,
            restore_servitor_on_reconnect: true,
            auto_loot: false,
            auto_loot_raids: false,
            disable_tutorial: false,
            raid_loot_rights_interval: 900,
            raid_loot_rights_cc_size: 45,
            respawn_restore_cp: 0.0,
            respawn_restore_hp: 65.0,
            respawn_restore_mp: 0.0,
            alt_party_range: 1500,
            max_pvtstore_buy_slots_dwarf: 5,
            max_pvtstore_buy_slots_other: 4,
            max_pvtstore_sell_slots_dwarf: 4,
            max_pvtstore_sell_slots_other: 3,
            player_delevel: true,
            death_penalty_chance: 20,
            delevel_minimum: 85,
            random_respawn_in_town: true,
            alt_party_max_members: 7,
            party_invite_timeout_secs: 30,
            blow_rate_chance_limit: 80.0,
            alt_leave_party_leader: false,
            enable_vitality: false,
            starting_vitality_points: MAX_VITALITY_POINTS,
            petitioning_allowed: true,
            max_petitions_per_player: 5,
            max_petitions_pending: 25,
            raidboss_use_vitality: false,
            party_xp_cutoff_method: "level".to_string(),
            party_xp_cutoff_level: 20,
            party_xp_cutoff_percent: 3.0,
            party_xp_cutoff_gaps: vec![(0, 9), (10, 14), (15, 99)],
            party_xp_cutoff_gap_percents: vec![100, 30, 0],
            alt_weight_limit: 1.0,
            inventory_max_no_dwarf: 80,
            inventory_max_dwarf: 100,
            inventory_max_gm: 250,
            inventory_max_quest_items: 100,
            crafting_enabled: true,
            dwarf_recipe_limit: 100,
            common_recipe_limit: 100,
            alt_sub_class_without_quests: false,
            alt_dual_class_without_quest: false,
            fee_delete_transfer_skills: 10_000_000,
            ability_points_reset_sp: 500_000_000,
            fee_delete_subclass_skills: 10_000_000,
            fee_delete_dualclass_skills: 20_000_000,
            awakening_enabled: true,
            support_classes_enabled: false,
            monster_book_enabled: false,
            factions_enabled: false,
            hardin_enable_all_races: true,
            hardin_enable_all_specs: false,
            hardin_same_awaken_group: true,
            hardin_retail_limitations: true,
            hardin_enable_dual_class_checks: true,
            hardin_enable_ertheias: false,
            hardin_removed_skills: FxHashMap::default(),
            auto_learn_skills: false,
            auto_learn_skills_without_items: true,
            auto_learn_divine_inspiration: false,
            divine_inspiration_sp_book_needed: true,
            expertise_penalty: true,
            decrease_skill_level: true,
            character_data_store_interval_ticks: 15 * 600,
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
            max_sp: 50_000_000_000,
            min_abnormal_state_success_rate: 10.0,
            max_abnormal_state_success_rate: 90.0,
            warehouse_slots_dwarf: 120,
            warehouse_slots_no_dwarf: 100,
            max_num_of_clans_in_ally: 3,
            clan_members_for_war: 15,
            max_buff_count: 24,
            max_subclass: 3,
            max_dance_count: 12,
            vampiric_attack_works_with_skills: true,
            vampiric_attack_affects_pvp: false,
            mp_vampiric_attack_work_with_melee: false,
            mp_vampiric_attack_affects_pvp: false,
            player_reflect_percent_limit: 100.0,
            non_player_reflect_percent_limit: 100.0,
            dance_consume_additional_mp: false,
            store_skill_cooltime: true,
            alt_store_dances: false,
            alt_store_toggles: false,
            dance_cancel_buff: false,
            max_free_teleport_level: 99,
            alt_karma_player_can_use_gk: false,
            alt_karma_player_can_shop: false,
            alt_karma_player_can_be_killed_in_peace_zone: false,
            alt_karma_player_can_teleport: true,
            alt_karma_player_can_trade: true,
            player_spawn_protection: 600,
            player_teleport_protection: 0,
            offset_on_teleport_enabled: true,
            max_offset_on_teleport: 50,
            disconnect_after_death: false,
            enchant_black_list: Vec::new(),
            augmentation_black_list: Vec::new(),
            disable_over_enchanting: true,
            over_enchant_protection: true,
            over_enchant_punishment: crate::model::punishment::IllegalActionPunishment::Jail,
            alt_allow_augment_pvp_items: false,
            alt_allow_augment_trade: false,
            alt_allow_augment_destroy: true,
            alt_clan_join_days: 1,
            alt_clan_create_days: 10,
            alt_clan_dissolve_days: 7,
            alt_ally_join_days_when_leaved: 1,
            alt_ally_join_days_when_dismissed: 1,
            alt_accept_clan_days_when_dismissed: 1,
            alt_create_ally_days_when_dissolved: 1,
            alt_members_can_withdraw_from_clan_wh: false,
            alt_clan_leader_instant_activation: false,
            alt_command_channel_friends: true,
            life_crystal_needed: true,
            alt_game_cancel_cast: true,
            alt_game_cancel_bow: false,
            alt_game_stun_break: true,
            fake_death_damage_stand: true,
            fake_death_untarget: false,
            player_fake_death_up_protection: 0,
            effect_tick_ratio_ms: 666,
            enable_alter_skills: true,
            triggered_buffs_max_amount: 12,
            armor_set_equip_active_skill_reuse_ms: 60_000,
            item_equip_active_skill_reuse_ms: 300_000,
            store_ui_settings: true,
            show_intro_video: true,
            enable_modify_skill_reuse: false,
            skill_reuse_list: FxHashMap::default(),
            subclass_store_skill_cooltime: false,
            summon_store_skill_cooltime: true,
            store_recipe_shop_list: false,
            starting_level: 1,
            starting_sp: 0,
            forbidden_names: Vec::new(),
            auto_loot_herbs: false,
            auto_loot_item_ids: rustc_hash::FxHashSet::default(),
            auto_loot_slot_limit: true,
            maximum_player_level: 100,
            base_subclass_level: 40,
            max_subclass_level: 80,
            base_dualclass_level: 85,
            auto_learn_fs_skills: true,
            allow_transform_without_quest: false,
            max_personal_fame_points: 100_000,
            fortress_zone_fame_task_frequency: 300,
            fortress_zone_fame_acquire_points: 0,
            max_bonus_exp: 0.0,
            max_bonus_sp: 0.0,
            player_movement_block_time_ms: 0,
            silence_mode_exclude: false,
            teleport_while_siege_in_progress: true,
            unstuck_interval: 300,
            teleport_watchdog_timeout_ticks: 0,
            calculate_magic_success_by_skill_magic_level: true,
            magic_failures: true,
            enable_modify_skill_duration: false,
            skill_duration_list: FxHashMap::default(),
        }
    }
}

fn cancel_by_hit(raw: &str) -> (bool, bool) {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cast" => (true, false),
        "bow" => (false, true),
        "all" => (true, true),
        _ => (false, false),
    }
}

fn parse_id_list(raw: &str) -> Vec<i32> {
    let mut ids: Vec<i32> = raw
        .split(',')
        .filter_map(|id| list_entry("a list of ids", id))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

impl CharacterConfig {
    /// What the client is told at the handshake. It hides a feature that is off,
    /// shows one that is not in the list, and skips a name it does not know.
    #[must_use]
    pub fn client_features(&self) -> Vec<(&'static str, bool)> {
        vec![
            ("monster_book", self.monster_book_enabled),
            ("factions", self.factions_enabled),
        ]
    }

    #[must_use]
    pub fn max_item_in_packet(&self) -> i32 {
        self.inventory_max_no_dwarf
            .max(self.inventory_max_dwarf)
            .max(self.inventory_max_gm)
    }

    /// The radius of a scattering teleport. `offset_on_teleport_enabled` does
    /// not gate it, and only teleports that ask for scatter may use it, never
    /// the shared teleport path.
    #[must_use]
    pub fn teleport_offset(&self) -> i32 {
        self.max_offset_on_teleport.max(0)
    }

    #[must_use]
    pub fn sp_ceiling(&self) -> i64 {
        if self.max_sp >= 0 {
            self.max_sp
        } else {
            i64::MAX
        }
    }

    #[must_use]
    pub fn inventory_limit(&self, race: i32) -> i32 {
        if race == crate::enums::Race::Dwarf as i32 {
            self.inventory_max_dwarf
        } else {
            self.inventory_max_no_dwarf
        }
    }

    /// A GM's limit comes before the race's. Everything that shows or enforces
    /// the bag size goes through this; the caller adds the `InventoryNormal`
    /// stat.
    #[must_use]
    pub fn inventory_limit_for(&self, race: i32, is_gm: bool) -> i32 {
        if is_gm {
            self.inventory_max_gm
        } else {
            self.inventory_limit(race)
        }
    }

    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one field per Character.ini key; a single literal makes the compiler check every field is read"
    )]
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, CHARACTER_CONFIG_FILE);
        let general = general_ini(root);
        let d = Self::default();
        Self {
            delete_days: p.get_int("DeleteCharAfterDays", 1),
            // Above 24 days this would overflow `i32`, so it is widened.
            mentor_penalty_for_mentee_complete: i64::from(
                p.get_int("MentorPenaltyForMenteeComplete", 1),
            ) * 86_400_000,
            mentor_penalty_for_mentee_leave: i64::from(p.get_int("MentorPenaltyForMenteeLeave", 2))
                * 86_400_000,
            starting_adena: i64::from(p.get_int("StartingAdena", 0)),
            max_adena: match p.get_long("MaxAdena", d.max_adena) {
                v if v < 0 => i64::MAX,
                v => v,
            },
            warehouse_slots_clan: p.get_int("MaximumWarehouseSlotsForClan", d.warehouse_slots_clan),
            alt_karma_player_can_use_warehouse: p.get_bool(
                "AltKarmaPlayerCanUseWareHouse",
                d.alt_karma_player_can_use_warehouse,
            ),
            freight_price: p.get_int("FreightPrice", d.freight_price),
            freight_slots: p.get_int("MaximumFreightSlots", d.freight_slots),
            keyboard_movement: p.get_bool("KeyboardMovement", true),
            restore_pet_on_reconnect: p.get_bool("RestorePetOnReconnect", true),
            restore_servitor_on_reconnect: p.get_bool("RestoreServitorOnReconnect", true),
            castle_zone_fame_task_frequency: p.get_int(
                "CastleZoneFameTaskFrequency",
                d.castle_zone_fame_task_frequency,
            ),
            castle_zone_fame_acquire_points: p.get_int(
                "CastleZoneFameAquirePoints",
                d.castle_zone_fame_acquire_points,
            ),
            fame_for_dead_players: p.get_bool("FameForDeadPlayers", d.fame_for_dead_players),
            enable_fame_system: p.get_bool("EnableFameSystem", d.enable_fame_system),
            remove_castle_circlets: p.get_bool("RemoveCastleCirclets", d.remove_castle_circlets),
            auto_loot: p.get_bool("AutoLoot", d.auto_loot),
            auto_loot_raids: p.get_bool("AutoLootRaids", d.auto_loot_raids),
            disable_tutorial: p.get_bool("DisableTutorial", d.disable_tutorial),
            raid_loot_rights_interval: u64::from(
                p.get_number::<u32>("RaidLootRightsInterval", 900),
            ),
            raid_loot_rights_cc_size: p.get_int("RaidLootRightsCCSize", 45),
            respawn_restore_cp: f64::from(p.get_float("RespawnRestoreCP", 0.0)),
            respawn_restore_hp: f64::from(p.get_float("RespawnRestoreHP", 65.0)),
            respawn_restore_mp: f64::from(p.get_float("RespawnRestoreMP", 0.0)),
            max_pvtstore_buy_slots_dwarf: p
                .get_int("MaxPvtStoreBuySlotsDwarf", d.max_pvtstore_buy_slots_dwarf),
            max_pvtstore_buy_slots_other: p
                .get_int("MaxPvtStoreBuySlotsOther", d.max_pvtstore_buy_slots_other),
            max_pvtstore_sell_slots_dwarf: p
                .get_int("MaxPvtStoreSellSlotsDwarf", d.max_pvtstore_sell_slots_dwarf),
            max_pvtstore_sell_slots_other: p
                .get_int("MaxPvtStoreSellSlotsOther", d.max_pvtstore_sell_slots_other),
            alt_party_range: p.get_int("AltPartyRange", d.alt_party_range),
            player_delevel: p.get_bool("Delevel", d.player_delevel),
            death_penalty_chance: p.get_int("DeathPenaltyChance", d.death_penalty_chance),
            delevel_minimum: p.get_int("DelevelMinimum", d.delevel_minimum),
            random_respawn_in_town: p
                .get_bool("RandomRespawnInTownEnabled", d.random_respawn_in_town),
            alt_party_max_members: p.get_number::<usize>("AltPartyMaxMembers", 7).max(2),
            party_invite_timeout_secs: p
                .get_int("PartyInviteTimeout", d.party_invite_timeout_secs)
                .clamp(1, 600),
            blow_rate_chance_limit: f64::from(p.get_int("BlowRateChanceLimit", 80)),
            alt_leave_party_leader: p.get_bool("AltLeavePartyLeader", d.alt_leave_party_leader),
            petitioning_allowed: p.get_bool("PetitioningAllowed", d.petitioning_allowed),
            max_petitions_per_player: p
                .get_int("MaxPetitionsPerPlayer", d.max_petitions_per_player),
            max_petitions_pending: p.get_int("MaxPetitionsPending", d.max_petitions_pending),
            enable_vitality: p.get_bool("EnableVitality", d.enable_vitality),
            starting_vitality_points: p
                .get_int("StartingVitalityPoints", d.starting_vitality_points)
                .clamp(0, MAX_VITALITY_POINTS),
            raidboss_use_vitality: p.get_bool("RaidbossUseVitality", d.raidboss_use_vitality),
            party_xp_cutoff_method: p.get_string("PartyXpCutoffMethod", "level").to_lowercase(),
            party_xp_cutoff_level: p.get_int("PartyXpCutoffLevel", 20),
            party_xp_cutoff_percent: f64::from(p.get_float("PartyXpCutoffPercent", 3.0)),
            party_xp_cutoff_gaps: p.get_pairs("PartyXpCutoffGaps", "0,9;10,14;15,99"),
            party_xp_cutoff_gap_percents: p.get_list("PartyXpCutoffGapPercent", "100;30;0", ';'),
            alt_weight_limit: f64::from(p.get_float("AltWeightLimit", d.alt_weight_limit.to_f32())),
            inventory_max_no_dwarf: p.get_int("MaximumSlotsForNoDwarf", d.inventory_max_no_dwarf),
            inventory_max_dwarf: p.get_int("MaximumSlotsForDwarf", d.inventory_max_dwarf),
            inventory_max_gm: p.get_int("MaximumSlotsForGMPlayer", d.inventory_max_gm),
            inventory_max_quest_items: p
                .get_int("MaximumSlotsForQuestItems", d.inventory_max_quest_items),
            crafting_enabled: p.get_bool("CraftingEnabled", d.crafting_enabled),
            dwarf_recipe_limit: p.get_int("DwarfRecipeLimit", d.dwarf_recipe_limit),
            common_recipe_limit: p.get_int("CommonRecipeLimit", d.common_recipe_limit),
            alt_sub_class_without_quests: p
                .get_bool("AltSubClassWithoutQuests", d.alt_sub_class_without_quests),
            alt_dual_class_without_quest: p
                .get_bool("AltDualClassWithoutQuest", d.alt_dual_class_without_quest),
            ability_points_reset_sp: p.get_long("AbilityPointsResetSP", d.ability_points_reset_sp),
            fee_delete_transfer_skills: p
                .get_long("FeeDeleteTransferSkills", d.fee_delete_transfer_skills),
            fee_delete_subclass_skills: p
                .get_long("FeeDeleteSubClassSkills", d.fee_delete_subclass_skills),
            fee_delete_dualclass_skills: p
                .get_long("FeeDeleteDualClassSkills", d.fee_delete_dualclass_skills),
            awakening_enabled: p.get_bool("AwakeningEnabled", d.awakening_enabled),
            support_classes_enabled: p.get_bool("SupportClassesEnabled", d.support_classes_enabled),
            monster_book_enabled: p.get_bool("MonsterBookEnabled", d.monster_book_enabled),
            factions_enabled: p.get_bool("FactionsEnabled", d.factions_enabled),
            hardin_enable_all_races: p.get_bool("HardinEnableAllRaces", d.hardin_enable_all_races),
            hardin_enable_all_specs: p.get_bool("HardinEnableAllSpecs", d.hardin_enable_all_specs),
            hardin_same_awaken_group: p
                .get_bool("HardinSameAwakenGroup", d.hardin_same_awaken_group),
            hardin_retail_limitations: p
                .get_bool("HardinRetailLimitations", d.hardin_retail_limitations),
            hardin_enable_dual_class_checks: p.get_bool(
                "HardinEnableDualClassChecks",
                d.hardin_enable_dual_class_checks,
            ),
            hardin_enable_ertheias: p.get_bool("HardinEnableErtheias", d.hardin_enable_ertheias),
            hardin_removed_skills: parse_hardin_removed_skills(
                &p.get_string("HardinRemovedSkills", ""),
            ),
            auto_learn_skills: p.get_bool("AutoLearnSkills", d.auto_learn_skills),
            auto_learn_skills_without_items: p.get_bool(
                "AutoLearnSkillsWithoutItems",
                d.auto_learn_skills_without_items,
            ),
            auto_learn_divine_inspiration: p.get_bool(
                "AutoLearnDivineInspiration",
                d.auto_learn_divine_inspiration,
            ),
            divine_inspiration_sp_book_needed: p.get_bool(
                "DivineInspirationSpBookNeeded",
                d.divine_inspiration_sp_book_needed,
            ),
            expertise_penalty: p.get_bool("ExpertisePenalty", d.expertise_penalty),
            decrease_skill_level: p.get_bool("DecreaseSkillOnDelevel", d.decrease_skill_level),
            character_data_store_interval_ticks: u64::from(
                general
                    .get_number::<u32>("CharacterDataStoreInterval", 15)
                    .max(1),
            ) * 600,
            run_spd_boost: f64::from(p.get_float("RunSpeedBoost", 35.0)),
            max_p_atk: f64::from(p.get_float("MaxPAtk", 999_999.0)),
            max_m_atk: f64::from(p.get_float("MaxMAtk", 999_999.0)),
            max_p_crit_rate: f64::from(p.get_float("MaxPCritRate", 500.0)),
            max_m_crit_rate: f64::from(p.get_float("MaxMCritRate", 200.0)),
            max_p_skill_crit_rate: f64::from(p.get_int("MaxPSkillCritRate", 2000)),
            max_p_atk_speed: f64::from(p.get_float("MaxPAtkSpeed", 1500.0)),
            max_m_atk_speed: f64::from(p.get_float("MaxMAtkSpeed", 1999.0)),
            max_evasion: f64::from(p.get_float("MaxEvasion", 250.0)),
            max_run_speed: f64::from(p.get_float("MaxRunSpeed", 300.0)),
            max_run_speed_summon: f64::from(p.get_float("MaxRunSpeedSummon", 350.0)),
            max_hp: f64::from(p.get_int("MaxHP", 150_000)),
            max_sp: p.get_long("MaxSp", 50_000_000_000),
            min_abnormal_state_success_rate: f64::from(
                p.get_int("MinAbnormalStateSuccessRate", 10),
            ),
            max_abnormal_state_success_rate: f64::from(
                p.get_int("MaxAbnormalStateSuccessRate", 90),
            ),
            warehouse_slots_dwarf: p.get_int("MaximumWarehouseSlotsForDwarf", 120),
            warehouse_slots_no_dwarf: p.get_int("MaximumWarehouseSlotsForNoDwarf", 100),
            max_num_of_clans_in_ally: p.get_number("AltMaxNumOfClansInAlly", 3),
            clan_members_for_war: p.get_number("AltClanMembersForWar", 15),
            max_buff_count: p.get_int("MaxBuffAmount", 24),
            max_subclass: p.get_int("MaxSubclass", 3).min(3),
            max_dance_count: p.get_int("MaxDanceAmount", 12),
            vampiric_attack_works_with_skills: p.get_bool(
                "VampiricAttackWorkWithSkills",
                d.vampiric_attack_works_with_skills,
            ),
            vampiric_attack_affects_pvp: PropertiesParser::load_rel(root, "config/PVP.ini")
                .get_bool("VampiricAttackAffectsPvP", d.vampiric_attack_affects_pvp),
            mp_vampiric_attack_work_with_melee: p.get_bool(
                "MpVampiricAttackWorkWithMelee",
                d.mp_vampiric_attack_work_with_melee,
            ),
            mp_vampiric_attack_affects_pvp: PropertiesParser::load_rel(root, "config/PVP.ini")
                .get_bool(
                    "MpVampiricAttackAffectsPvP",
                    d.mp_vampiric_attack_affects_pvp,
                ),
            player_reflect_percent_limit: f64::from(p.get_float(
                "PlayerReflectPercentLimit",
                d.player_reflect_percent_limit.to_f32(),
            )),
            non_player_reflect_percent_limit: f64::from(p.get_float(
                "NonPlayerReflectPercentLimit",
                d.non_player_reflect_percent_limit.to_f32(),
            )),
            dance_consume_additional_mp: p
                .get_bool("DanceConsumeAdditionalMP", d.dance_consume_additional_mp),
            store_skill_cooltime: p.get_bool("StoreSkillCooltime", d.store_skill_cooltime),
            alt_store_dances: p.get_bool("AltStoreDances", d.alt_store_dances),
            alt_store_toggles: p.get_bool("AltStoreToggles", d.alt_store_toggles),
            dance_cancel_buff: p.get_bool("DanceCancelBuff", d.dance_cancel_buff),
            max_free_teleport_level: p.get_int("MaxFreeTeleportLevel", d.max_free_teleport_level),
            alt_karma_player_can_use_gk: p
                .get_bool("AltKarmaPlayerCanUseGK", d.alt_karma_player_can_use_gk),
            alt_karma_player_can_shop: p
                .get_bool("AltKarmaPlayerCanShop", d.alt_karma_player_can_shop),
            alt_karma_player_can_be_killed_in_peace_zone: p.get_bool(
                "AltKarmaPlayerCanBeKilledInPeaceZone",
                d.alt_karma_player_can_be_killed_in_peace_zone,
            ),
            alt_karma_player_can_teleport: p
                .get_bool("AltKarmaPlayerCanTeleport", d.alt_karma_player_can_teleport),
            alt_karma_player_can_trade: p
                .get_bool("AltKarmaPlayerCanTrade", d.alt_karma_player_can_trade),
            player_spawn_protection: p.get_int("PlayerSpawnProtection", d.player_spawn_protection),
            player_teleport_protection: p
                .get_int("PlayerTeleportProtection", d.player_teleport_protection),
            offset_on_teleport_enabled: p
                .get_bool("OffsetOnTeleportEnabled", d.offset_on_teleport_enabled),
            max_offset_on_teleport: p.get_int("MaxOffsetOnTeleport", d.max_offset_on_teleport),
            disconnect_after_death: p.get_bool("DisconnectAfterDeath", d.disconnect_after_death),
            enchant_black_list: parse_id_list(&p.get_string("EnchantBlackList", "")),
            augmentation_black_list: parse_id_list(&p.get_string("AugmentationBlackList", "")),
            disable_over_enchanting: p.get_bool("DisableOverEnchanting", d.disable_over_enchanting),
            over_enchant_protection: p.get_bool("OverEnchantProtection", d.over_enchant_protection),
            over_enchant_punishment:
                crate::model::punishment::IllegalActionPunishment::find_by_name(
                    &p.get_string("OverEnchantPunishment", "JAIL"),
                ),
            alt_allow_augment_pvp_items: p
                .get_bool("AltAllowAugmentPvPItems", d.alt_allow_augment_pvp_items),
            alt_allow_augment_trade: p.get_bool("AltAllowAugmentTrade", d.alt_allow_augment_trade),
            alt_allow_augment_destroy: p
                .get_bool("AltAllowAugmentDestroy", d.alt_allow_augment_destroy),
            alt_clan_join_days: p.get_int("DaysBeforeJoinAClan", d.alt_clan_join_days),
            alt_clan_create_days: p.get_int("DaysBeforeCreateAClan", d.alt_clan_create_days),
            alt_clan_dissolve_days: p
                .get_int("DaysToPassToDissolveAClan", d.alt_clan_dissolve_days),
            alt_ally_join_days_when_leaved: p.get_int(
                "DaysBeforeJoinAllyWhenLeaved",
                d.alt_ally_join_days_when_leaved,
            ),
            alt_ally_join_days_when_dismissed: p.get_int(
                "DaysBeforeJoinAllyWhenDismissed",
                d.alt_ally_join_days_when_dismissed,
            ),
            alt_accept_clan_days_when_dismissed: p.get_int(
                "DaysBeforeAcceptNewClanWhenDismissed",
                d.alt_accept_clan_days_when_dismissed,
            ),
            alt_create_ally_days_when_dissolved: p.get_int(
                "DaysBeforeCreateNewAllyWhenDissolved",
                d.alt_create_ally_days_when_dissolved,
            ),
            alt_members_can_withdraw_from_clan_wh: p.get_bool(
                "AltMembersCanWithdrawFromClanWH",
                d.alt_members_can_withdraw_from_clan_wh,
            ),
            alt_clan_leader_instant_activation: p.get_bool(
                "AltClanLeaderInstantActivation",
                d.alt_clan_leader_instant_activation,
            ),
            alt_command_channel_friends: p
                .get_bool("AltCommandChannelFriends", d.alt_command_channel_friends),
            life_crystal_needed: p.get_bool("LifeCrystalNeeded", d.life_crystal_needed),
            alt_game_cancel_cast: cancel_by_hit(&p.get_string("AltGameCancelByHit", "Cast")).0,
            alt_game_cancel_bow: cancel_by_hit(&p.get_string("AltGameCancelByHit", "Cast")).1,
            alt_game_stun_break: p.get_bool("BreakStun", d.alt_game_stun_break),
            fake_death_damage_stand: p.get_bool("FakeDeathDamageStand", d.fake_death_damage_stand),
            fake_death_untarget: p.get_bool("FakeDeathUntarget", d.fake_death_untarget),
            player_fake_death_up_protection: p.get_int(
                "PlayerFakeDeathUpProtection",
                d.player_fake_death_up_protection,
            ),
            effect_tick_ratio_ms: p.get_long("EffectTickRatio", d.effect_tick_ratio_ms),
            enable_alter_skills: p.get_bool("EnableAlterSkills", d.enable_alter_skills),
            triggered_buffs_max_amount: p
                .get_int("MaxTriggeredBuffAmount", d.triggered_buffs_max_amount),
            armor_set_equip_active_skill_reuse_ms: p.get_int(
                "ArmorSetEquipActiveSkillReuse",
                d.armor_set_equip_active_skill_reuse_ms,
            ),
            item_equip_active_skill_reuse_ms: p.get_int(
                "ItemEquipActiveSkillReuse",
                d.item_equip_active_skill_reuse_ms,
            ),
            store_ui_settings: p.get_bool("StoreCharUiSettings", d.store_ui_settings),
            show_intro_video: p.get_bool("ShowIntroVideo", d.show_intro_video),
            enable_modify_skill_reuse: p
                .get_bool("EnableModifySkillReuse", d.enable_modify_skill_reuse),
            skill_reuse_list: p.get_pairs("SkillReuseList", ""),
            subclass_store_skill_cooltime: p.get_bool(
                "SubclassStoreSkillCooltime",
                d.subclass_store_skill_cooltime,
            ),
            summon_store_skill_cooltime: p
                .get_bool("SummonStoreSkillCooltime", d.summon_store_skill_cooltime),
            store_recipe_shop_list: p.get_bool("StoreRecipeShopList", d.store_recipe_shop_list),
            starting_level: p.get_int("StartingLevel", d.starting_level),
            starting_sp: p.get_long("StartingSP", d.starting_sp),
            forbidden_names: p
                .get_string("ForbiddenNames", "")
                .split(',')
                .map(|n| n.trim().to_ascii_lowercase())
                .filter(|n| !n.is_empty())
                .collect(),
            auto_loot_herbs: p.get_bool("AutoLootHerbs", d.auto_loot_herbs),
            auto_loot_item_ids: p.get_list("AutoLootItemIds", "", ','),
            auto_loot_slot_limit: p.get_bool("AutoLootSlotLimit", d.auto_loot_slot_limit),
            // The stored cap is the ini value plus one.
            maximum_player_level: i32::from(p.get_number::<u8>("MaximumPlayerLevel", 99)) + 1,
            base_subclass_level: p.get_int("BaseSubclassLevel", d.base_subclass_level),
            max_subclass_level: p.get_int("MaxSubclassLevel", d.max_subclass_level),
            base_dualclass_level: p.get_int("BaseDualclassLevel", d.base_dualclass_level),
            auto_learn_fs_skills: p
                .get_bool("AutoLearnForgottenScrollSkills", d.auto_learn_fs_skills),
            allow_transform_without_quest: p.get_bool(
                "AltTransformationWithoutQuest",
                d.allow_transform_without_quest,
            ),
            max_personal_fame_points: p
                .get_int("MaxPersonalFamePoints", d.max_personal_fame_points),
            fortress_zone_fame_task_frequency: p.get_int(
                "FortressZoneFameTaskFrequency",
                d.fortress_zone_fame_task_frequency,
            ),
            fortress_zone_fame_acquire_points: p.get_int(
                "FortressZoneFameAquirePoints",
                d.fortress_zone_fame_acquire_points,
            ),
            max_bonus_exp: f64::from(p.get_float("MaxExpBonus", 0.0)),
            max_bonus_sp: f64::from(p.get_float("MaxSpBonus", 0.0)),
            player_movement_block_time_ms: p.get_int_times("NpcTalkBlockingTime", 0, 1000),
            silence_mode_exclude: p.get_bool("SilenceModeExclude", d.silence_mode_exclude),
            teleport_while_siege_in_progress: p.get_bool(
                "TeleportWhileSiegeInProgress",
                d.teleport_while_siege_in_progress,
            ),
            unstuck_interval: p.get_int("UnstuckInterval", d.unstuck_interval),
            teleport_watchdog_timeout_ticks: p.get_int("TeleportWatchdogTimeout", 0).to_u64() * 10,
            calculate_magic_success_by_skill_magic_level: p.get_bool(
                "CalculateMagicSuccessBySkillMagicLevel",
                d.calculate_magic_success_by_skill_magic_level,
            ),
            magic_failures: p.get_bool("MagicFailures", d.magic_failures),
            enable_modify_skill_duration: p
                .get_bool("EnableModifySkillDuration", d.enable_modify_skill_duration),
            skill_duration_list: if p
                .get_bool("EnableModifySkillDuration", d.enable_modify_skill_duration)
            {
                p.get_pairs("SkillDurationList", "")
            } else {
                FxHashMap::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn cancel_by_hit_parses_its_four_settings() {
        assert_eq!(cancel_by_hit("cast"), (true, false));
        assert_eq!(cancel_by_hit("bow"), (false, true));
        assert_eq!(cancel_by_hit("all"), (true, true));
        assert_eq!(cancel_by_hit("  ALL "), (true, true), "trimmed, any case");
        assert_eq!(cancel_by_hit("none"), (false, false));
        assert_eq!(cancel_by_hit(""), (false, false));
    }

    #[test]
    fn id_lists_are_sorted_and_deduped_like_javas() {
        assert_eq!(parse_id_list("3,1,2"), vec![1, 2, 3]);
        assert_eq!(parse_id_list("5, 5 ,4"), vec![4, 5], "trimmed and deduped");
        assert_eq!(parse_id_list(""), Vec::<i32>::new());
        assert_eq!(parse_id_list("7,,8"), vec![7, 8], "empty entries skipped");
        assert_eq!(parse_id_list("9,oops,10"), vec![9, 10], "junk skipped");
        let ids = parse_id_list("7827,7816,7820");
        assert!(ids.binary_search(&7816).is_ok());
        assert!(ids.binary_search(&7817).is_err());
    }

    use super::*;

    #[test]
    fn skill_duration_list_parses_id_second_pairs() {
        let m: FxHashMap<i32, i32> = crate::config::common::parse_tuples_separated_by_semicolon(
            "1078,7200;1085,7200; 264,3600 ;bad;309,",
        );
        assert_eq!(m.get(&1078), Some(&7200));
        assert_eq!(m.get(&1085), Some(&7200));
        assert_eq!(m.get(&264), Some(&3600));
        assert_eq!(m.get(&309), None, "missing value is skipped, not defaulted");
        assert_eq!(m.len(), 3);
    }
}
