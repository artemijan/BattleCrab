use commons::config::PropertiesParser;
use commons::number::ToNumber;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatScope {
    #[default]
    Region,
    GmOnly,
    Global,
    Off,
}

impl ChatScope {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("on") {
            Self::Region
        } else if raw.eq_ignore_ascii_case("gm") {
            Self::GmOnly
        } else if raw.eq_ignore_ascii_case("global") {
            Self::Global
        } else {
            Self::Off
        }
    }
}

const GENERAL_CONFIG_FILE: &str = "config/General.ini";

pub(super) fn general_ini(root: &str) -> PropertiesParser {
    PropertiesParser::load_rel(root, GENERAL_CONFIG_FILE)
}

/// How many Proofs of Battle the quests "For Glory" and "For Honor" need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExaltedProofs {
    pub glory: i64,
    pub honor: i64,
}

impl Default for ExaltedProofs {
    fn default() -> Self {
        Self {
            glory: 80,
            honor: 100,
        }
    }
}

impl ExaltedProofs {
    fn from_parser(p: &PropertiesParser, d: Self) -> Self {
        // `item id,count`; the quests have their item fixed.
        let count = |key: &str, item_id: i32, default: i64| {
            let pairs: Vec<(i32, i64)> = p.get_pairs(key, &format!("{item_id},{default}"));
            pairs.first().map_or(default, |&(_, count)| count)
        };
        Self {
            glory: count("ExaltedForGloryItemMax", 45872, d.glory),
            honor: count("ExaltedForHonorItemMax", 45873, d.honor),
        }
    }
}

pub const DEVELOPMENT_CONFIG_FILE: &str = "config/Development.ini";
pub const ID_MANAGER_CONFIG_FILE: &str = "config/IdManager.ini";

#[derive(Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of General.ini"
)]
pub struct GeneralConfig {
    pub gm_hero_aura: bool,
    pub story_quest_reward_buff: bool,
    pub gm_startup_builder_hide: bool,
    pub gm_startup_invulnerable: bool,
    pub gm_startup_invisible: bool,
    pub gm_startup_silence: bool,
    /// `AllowWear`: whether the try-on shop works at all.
    pub allow_wear: bool,
    pub wear_delay: i32,
    /// Charged per previewed slot, not per request.
    pub wear_price: i32,
    pub gm_startup_auto_list: bool,
    pub gm_startup_diet_mode: bool,
    pub gm_give_special_skills: bool,
    pub gm_give_special_aura_skills: bool,

    /// Seconds; 0 means never. NPC drops always; player drops only with
    /// [`Self::destroy_dropped_player_item`].
    pub autodestroy_item_after: u64,
    /// Seconds. Gated independently of `AutoDestroyDroppedItemAfter`: a
    /// non-zero value applies even with ordinary auto-destroy off.
    pub herb_auto_destroy_time: u64,
    pub destroy_dropped_player_item: bool,
    pub destroy_equipable_player_item: bool,
    pub protected_items: Vec<i32>,
    pub jail_disable_transaction: bool,
    pub allow_party_in_same_event: bool,
    pub jail_disable_chat: bool,

    pub allow_water: bool,

    pub no_spawns: bool,
    pub show_script_load_in_logs: bool,
    pub debug_client_packets: bool,
    pub debug_ex_client_packets: bool,
    pub debug_server_packets: bool,
    pub excluded_packets: Vec<String>,
    pub grids_always_on: bool,
    pub grid_neighbor_turn_on_secs: i32,
    /// Seconds a region stays awake after the last player leaves, so NPCs
    /// walking home do not freeze.
    pub grid_neighbor_turn_off_secs: i32,
    pub show_server_news: bool,

    /// 0: peace zones always apply. 1: a player with a siege state is exempt,
    /// checked only on zone entry. 2: peace zones are off.
    pub peace_zone_mode: i32,
    pub jail_is_pvp: bool,
    /// Minutes; 0 disables the eject.
    pub eject_dead_player_time_min: i32,
    pub instance_finish_time_min: i32,
    pub restore_player_instance: bool,

    pub order_quest_list_by_quest_id: bool,
    pub auto_delete_invalid_quest_data: bool,
    pub no_quests: bool,
    pub show_quest_load_in_logs: bool,

    pub allow_warehouse: bool,
    pub allow_refund: bool,
    pub allow_fishing: bool,
    pub allow_boat: bool,
    pub boat_broadcast_radius: i32,
    pub allow_cursed_weapons: bool,
    pub allow_discard_item: bool,
    /// `on`: the speaker's map region. `gm`: the same but only for a GM.
    /// `global`: the whole server. Any other value silently drops the line.
    pub trade_chat: ChatScope,
    pub global_chat: ChatScope,
    pub minimum_chat_level: i32,

    pub custom_npc_data: bool,
    pub custom_skills_load: bool,
    pub custom_items_load: bool,
    pub custom_multisell_load: bool,
    pub custom_buylist_load: bool,
    pub alt_birthday_gift: i32,
    pub alt_birthday_mail_subject: String,
    pub alt_birthday_mail_text: String,
    pub correct_prices: bool,
    pub exalted_proofs: ExaltedProofs,
    pub multisell_amount_limit: i64,
    /// With the cache on, it is also the existence oracle: a file added after
    /// boot is invisible until `//reload html`.
    pub htm_cache: bool,
    pub check_html_encoding: bool,

    pub save_dropped_item: bool,
    /// Minutes.
    pub save_dropped_item_interval_minutes: i32,
    pub empty_dropped_item_table_after_load: bool,
    /// Only when saving is off: stops rows from an earlier saving period coming
    /// back when it is turned on again.
    pub clear_dropped_item_table: bool,
    /// When on, undestroyable items and cursed weapons can be destroyed. A GM
    /// is exempt from the undestroyable check but not the cursed-weapon one.
    pub destroy_all_items: bool,
    /// When off, adding a non-stackable item in quantity gives one instance of
    /// 1 and drops the rest.
    pub multiple_item_drop: bool,
    pub update_items_on_char_store: bool,
    /// `<= 0` makes saving a location free.
    pub bookmark_consume_item_id: i32,
    pub enable_block_checker_event: bool,
    pub min_block_checker_team_members: usize,
    pub hbce_fair_play: bool,
    pub database_clean_up: bool,
    pub first_object_id: i32,
    pub last_object_id: i32,

    /// True restricts: a GM is still bound by skill conditions.
    pub gm_skill_restriction: bool,
    pub gm_item_restriction: bool,
    pub gm_trade_restricted_items: bool,
    pub gm_restart_fighting: bool,
    pub gm_announcer_name: bool,
    pub gm_debug_html_paths: bool,
    pub use_super_haste_as_gm_speed: bool,
    /// 0 means no promotion.
    pub default_access_level: i32,
    pub only_gm_items_free: bool,
    pub server_gm_only: bool,

    pub skill_check_enable: bool,
    pub skill_check_remove: bool,
    /// False exempts a GM from the check.
    pub skill_check_gm: bool,

    pub enable_falling_damage: bool,

    pub allow_manor: bool,
    pub alt_manor_save_all_actions: bool,
    pub alt_manor_save_period_rate: i32,
    pub alt_manor_refresh_time: i32,
    pub alt_manor_refresh_min: i32,
    pub alt_manor_maintenance_min: i32,
    pub alt_manor_approve_time: i32,
    pub alt_manor_approve_min: i32,

    pub allow_mail: bool,
    pub allow_attachments: bool,

    pub allow_race: bool,

    pub alt_item_auction_enabled: bool,
    /// Days a finished auction and its bids are kept; also the age after which
    /// a bid can't be cancelled.
    pub alt_item_auction_expired_after_days: i32,
    /// Seconds; 0 disables the extension.
    pub alt_item_auction_time_extends_on_bid: i64,

    pub world_chat_enabled: bool,
    pub world_chat_min_level: i32,
    pub world_chat_points_per_day: i32,
    /// Seconds; 0 disables the reuse window.
    pub world_chat_interval_secs: i64,

    pub log_chat: bool,
    pub log_items: bool,
    pub log_items_small_log: bool,
    pub log_items_ids_only: bool,
    pub log_items_ids_list: Vec<i32>,
    pub log_item_enchants: bool,
    pub log_skill_enchants: bool,
    pub gm_audit: bool,
    pub default_punish: crate::model::punishment::IllegalActionPunishment,
    /// Seconds, for `KICKBAN` / `JAIL`; 0 means one hundred years.
    pub default_punish_param: i64,
}

impl GeneralConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let mut g = Self::from_parser(&general_ini(root));
        g.apply_development(&PropertiesParser::load_rel(root, DEVELOPMENT_CONFIG_FILE));
        let id = PropertiesParser::load_rel(root, ID_MANAGER_CONFIG_FILE);
        g.database_clean_up = id.get_bool("DatabaseCleanUp", true);
        g.first_object_id = id.get_int("FirstObjectId", 268_435_456);
        g.last_object_id = id.get_int("LastObjectId", i32::MAX);
        g
    }

    fn apply_development(&mut self, p: &PropertiesParser) {
        self.no_quests = p.get_bool("NoQuests", false);
        self.no_spawns = p.get_bool("NoSpawns", false);
        self.show_quest_load_in_logs = p.get_bool("ShowQuestLoadInLogs", false);
        self.show_script_load_in_logs = p.get_bool("ShowScriptLoadInLogs", false);
        self.debug_client_packets = p.get_bool("DebugClientPackets", false);
        self.debug_ex_client_packets = p.get_bool("DebugExClientPackets", false);
        self.debug_server_packets = p.get_bool("DebugServerPackets", false);
        self.excluded_packets = p
            .get_string("ExcludedPacketList", "")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            gm_hero_aura: p.get_bool("GMHeroAura", d.gm_hero_aura),
            story_quest_reward_buff: p.get_bool("StoryQuestRewardBuff", true),
            gm_startup_builder_hide: p.get_bool("GMStartupBuilderHide", d.gm_startup_builder_hide),
            gm_startup_invulnerable: p.get_bool("GMStartupInvulnerable", d.gm_startup_invulnerable),
            gm_startup_invisible: p.get_bool("GMStartupInvisible", d.gm_startup_invisible),
            gm_startup_silence: p.get_bool("GMStartupSilence", d.gm_startup_silence),
            allow_wear: p.get_bool("AllowWear", true),
            wear_delay: p.get_int("WearDelay", 5),
            wear_price: p.get_int("WearPrice", 10),
            gm_startup_auto_list: p.get_bool("GMStartupAutoList", d.gm_startup_auto_list),
            gm_startup_diet_mode: p.get_bool("GMStartupDietMode", d.gm_startup_diet_mode),
            gm_give_special_skills: p.get_bool("GMGiveSpecialSkills", d.gm_give_special_skills),
            gm_give_special_aura_skills: p
                .get_bool("GMGiveSpecialAuraSkills", d.gm_give_special_aura_skills),
            autodestroy_item_after: p.get_int("AutoDestroyDroppedItemAfter", 0).to_u64(),
            herb_auto_destroy_time: u64::from(p.get_number::<u32>("AutoDestroyHerbTime", 60)),
            destroy_dropped_player_item: p
                .get_bool("DestroyPlayerDroppedItem", d.destroy_dropped_player_item),
            destroy_equipable_player_item: p
                .get_bool("DestroyEquipableItem", d.destroy_equipable_player_item),
            protected_items: p.get_list("ListOfProtectedItems", "", ','),
            jail_disable_transaction: p
                .get_bool("JailDisableTransaction", d.jail_disable_transaction),
            allow_party_in_same_event: p.get_bool("AllowPartyInSameEvent", true),
            jail_disable_chat: p.get_bool("JailDisableChat", true),
            allow_water: p.get_bool("AllowWater", true),
            enable_falling_damage: p.get_bool("EnableFallingDamage", true),
            no_spawns: false,
            show_script_load_in_logs: false,
            debug_client_packets: false,
            debug_ex_client_packets: false,
            debug_server_packets: false,
            excluded_packets: Vec::new(),
            grids_always_on: p.get_bool("GridsAlwaysOn", false),
            grid_neighbor_turn_on_secs: p.get_int("GridNeighborTurnOnTime", 1),
            grid_neighbor_turn_off_secs: p.get_int("GridNeighborTurnOffTime", 90),
            show_server_news: p.get_bool("ShowServerNews", false),
            peace_zone_mode: p.get_int("PeaceZoneMode", 0),
            jail_is_pvp: p.get_bool("JailIsPvp", false),
            eject_dead_player_time_min: p.get_int("EjectDeadPlayerTime", 1),
            instance_finish_time_min: p.get_int("DefaultFinishTime", 5),
            restore_player_instance: p.get_bool("RestorePlayerInstance", false),
            order_quest_list_by_quest_id: p.get_bool("OrderQuestListByQuestId", true),
            auto_delete_invalid_quest_data: p.get_bool("AutoDeleteInvalidQuestData", false),
            no_quests: false,
            show_quest_load_in_logs: false,
            allow_warehouse: p.get_bool("AllowWarehouse", true),
            allow_refund: p.get_bool("AllowRefund", true),
            allow_fishing: p.get_bool("AllowFishing", true),
            allow_boat: p.get_bool("AllowBoat", true),
            boat_broadcast_radius: p.get_int("BoatBroadcastRadius", 20000),
            allow_cursed_weapons: p.get_bool("AllowCursedWeapons", true),
            allow_discard_item: p.get_bool("AllowDiscardItem", true),
            trade_chat: ChatScope::parse(&p.get_string("TradeChat", "ON")),
            global_chat: ChatScope::parse(&p.get_string("GlobalChat", "ON")),
            minimum_chat_level: p.get_int("MinimumChatLevel", 0),
            custom_npc_data: p.get_bool("CustomNpcData", false),
            custom_skills_load: p.get_bool("CustomSkillsLoad", false),
            custom_items_load: p.get_bool("CustomItemsLoad", false),
            custom_multisell_load: p.get_bool("CustomMultisellLoad", false),
            custom_buylist_load: p.get_bool("CustomBuyListLoad", false),
            alt_birthday_gift: p.get_int("AltBirthdayGift", 7541),
            alt_birthday_mail_subject: p
                .get_string("AltBirthdayMailSubject", "Happy Birthday!"),
            alt_birthday_mail_text: p.get_string(
                "AltBirthdayMailText",
                "Hello Adventurer!! Seeing as you're one year older now, I thought I would send you some birthday cheer :) Please find your birthday pack attached. May these gifts bring you joy and happiness on this very special day.\n\nSincerely, Alegria",
            ),
            correct_prices: p.get_bool("CorrectPrices", true),
            exalted_proofs: ExaltedProofs::from_parser(p, d.exalted_proofs),
            multisell_amount_limit: p.get_long("MultisellAmountLimit", 10000),
            htm_cache: p.get_bool("HtmCache", true),
            check_html_encoding: p.get_bool("CheckHtmlEncoding", true),
            save_dropped_item: p.get_bool("SaveDroppedItem", false),
            save_dropped_item_interval_minutes: p.get_int("SaveDroppedItemInterval", 60),
            empty_dropped_item_table_after_load: p
                .get_bool("EmptyDroppedItemTableAfterLoad", false),
            clear_dropped_item_table: p.get_bool("ClearDroppedItemTable", false),
            destroy_all_items: p.get_bool("DestroyAllItems", false),
            multiple_item_drop: p.get_bool("MultipleItemDrop", true),
            update_items_on_char_store: p.get_bool("UpdateItemsOnCharStore", false),
            bookmark_consume_item_id: p.get_int("BookmarkConsumeItemId", -1),
            enable_block_checker_event: p.get_bool("EnableBlockCheckerEvent", false),
            min_block_checker_team_members: p.get_int("BlockCheckerMinTeamMembers", 2).clamp(1, 6)
                .to_usize(),
            hbce_fair_play: p.get_bool("HBCEFairPlay", false),
            database_clean_up: true,
            first_object_id: 268_435_456,
            last_object_id: i32::MAX,
            gm_skill_restriction: p.get_bool("GMSkillRestriction", false),
            gm_item_restriction: p.get_bool("GMItemRestriction", false),
            gm_trade_restricted_items: p.get_bool("GMTradeRestrictedItems", false),
            gm_restart_fighting: p.get_bool("GMRestartFighting", true),
            gm_announcer_name: p.get_bool("GMShowAnnouncerName", false),
            gm_debug_html_paths: p.get_bool("GMDebugHtmlPaths", true),
            use_super_haste_as_gm_speed: p.get_bool("UseSuperHasteAsGMSpeed", false),
            server_gm_only: p.get_bool("ServerGMOnly", false),
            only_gm_items_free: p.get_bool("OnlyGMItemsFree", true),
            default_access_level: p.get_int("DefaultAccessLevel", 0),
            skill_check_enable: p.get_bool("SkillCheckEnable", false),
            skill_check_remove: p.get_bool("SkillCheckRemove", false),
            skill_check_gm: p.get_bool("SkillCheckGM", true),
            allow_manor: p.get_bool("AllowManor", d.allow_manor),
            alt_manor_save_all_actions: p
                .get_bool("AltManorSaveAllActions", d.alt_manor_save_all_actions),
            alt_manor_save_period_rate: p.get_int("AltManorSavePeriodRate", 2),
            alt_manor_refresh_time: p.get_int("AltManorRefreshTime", 20),
            alt_manor_refresh_min: p.get_int("AltManorRefreshMin", 0),
            alt_manor_maintenance_min: p.get_int("AltManorMaintenanceMin", 6),
            alt_manor_approve_time: p.get_int("AltManorApproveTime", 4),
            alt_manor_approve_min: p.get_int("AltManorApproveMin", 30),
            allow_mail: p.get_bool("AllowMail", true),
            allow_attachments: p.get_bool("AllowAttachments", true),
            allow_race: p.get_bool("AllowRace", d.allow_race),
            alt_item_auction_enabled: p.get_bool("AltItemAuctionEnabled", true),
            alt_item_auction_expired_after_days: p.get_int("AltItemAuctionExpiredAfter", 14),
            alt_item_auction_time_extends_on_bid: i64::from(p.get_int("AltItemAuctionTimeExtendsOnBid", 0))
                * 1000,
            world_chat_enabled: p.get_bool("WorldChatEnabled", true),
            world_chat_min_level: p.get_int("WorldChatMinLevel", 95),
            world_chat_points_per_day: p.get_int("WorldChatPointsPerDay", 10),
            world_chat_interval_secs: p.get_duration_secs("WorldChatInterval", 20),
            log_chat: p.get_bool("LogChat", d.log_chat),
            log_items: p.get_bool("LogItems", d.log_items),
            log_items_small_log: p.get_bool("LogItemsSmallLog", d.log_items_small_log),
            log_items_ids_only: p.get_bool("LogItemsIdsOnly", d.log_items_ids_only),
            log_items_ids_list: p.get_list("LogItemsIdsList", "", ','),
            log_item_enchants: p.get_bool("LogItemEnchants", d.log_item_enchants),
            log_skill_enchants: p.get_bool("LogSkillEnchants", d.log_skill_enchants),
            gm_audit: p.get_bool("GMAudit", d.gm_audit),
            default_punish: crate::model::punishment::IllegalActionPunishment::find_by_name(
                &p.get_string("DefaultPunish", "KICK"),
            ),
            default_punish_param: match i64::from(p.get_int("DefaultPunishParam", 0)) {
                0 => 3_155_695_200,
                v => v,
            },
        }
    }

    #[must_use]
    pub fn should_log_item(&self, item_id: i32, equipable: bool) -> bool {
        const ADENA_ID: i32 = crate::item_data::ADENA_ID;
        (self.log_items && !self.log_items_small_log && !self.log_items_ids_only)
            || (self.log_items_small_log && (equipable || item_id == ADENA_ID))
            || (self.log_items_ids_only && self.log_items_ids_list.contains(&item_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn general(body: &str) -> GeneralConfig {
        GeneralConfig::from_parser(&PropertiesParser::from_content("General.ini", body))
    }

    #[test]
    fn item_auctions_run_when_the_key_is_missing() {
        assert!(general("").alt_item_auction_enabled);
    }

    #[test]
    fn values_are_converted_and_clamped_on_load() {
        let g = general(
            "WorldChatInterval = 2mins\n\
             AltItemAuctionTimeExtendsOnBid = 30\n\
             AutoDestroyDroppedItemAfter = -5\n\
             BlockCheckerMinTeamMembers = 9\n\
             ListOfProtectedItems = 57, x,5575\n\
             DefaultPunishParam = 60\n\
             ExaltedForGloryItemMax = 45872,3\n\
             ExaltedForHonorItemMax = 45873, 4\n",
        );
        assert_eq!(
            g.world_chat_interval_secs, 120,
            "a time pattern, in seconds"
        );
        assert_eq!(
            g.alt_item_auction_time_extends_on_bid, 30_000,
            "seconds to milliseconds"
        );
        assert_eq!(g.autodestroy_item_after, 0, "never negative");
        assert_eq!(g.min_block_checker_team_members, 6, "at most six a side");
        assert_eq!(g.protected_items, vec![57, 5575], "junk skipped");
        assert_eq!(g.default_punish_param, 60, "taken as written");
        assert_eq!(g.exalted_proofs, ExaltedProofs { glory: 3, honor: 4 });
        assert_eq!(
            general("DefaultPunishParam = 0\n").default_punish_param,
            3_155_695_200,
            "0 is a hundred years"
        );
    }
}
