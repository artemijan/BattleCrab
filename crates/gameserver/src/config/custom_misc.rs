//! The small `config/Custom/*.ini` files — one struct per file, grouped here
//! because none of them is more than a handful of keys.
//!
//! Each is enabled on this dist and live in Java, which is what pulls it back
//! inside the scope gate (`docs/SCOPE.md`) ("the Mobius `config/Custom/*` features are
//! out of scope **except any the operator explicitly enables**"). See
//! `PLAN_G33_CUSTOM_INI_AUDIT.md` for the audit that found them.

use commons::config::PropertiesParser;

pub const ALLOWED_PLAYER_RACES_CONFIG_FILE: &str = "config/Custom/AllowedPlayerRaces.ini";
pub const BANKING_CONFIG_FILE: &str = "config/Custom/Banking.ini";
pub const REBIRTH_CONFIG_FILE: &str = "config/Custom/Rebirth.ini";
pub const BOSS_ANNOUNCEMENTS_CONFIG_FILE: &str = "config/Custom/BossAnnouncements.ini";
pub const ONLINE_INFO_CONFIG_FILE: &str = "config/Custom/OnlineInfo.ini";
pub const PRIVATE_STORE_RANGE_CONFIG_FILE: &str = "config/Custom/PrivateStoreRange.ini";
pub const WALKER_BOT_PROTECTION_CONFIG_FILE: &str = "config/Custom/WalkerBotProtection.ini";
pub const CUSTOM_MAIL_MANAGER_CONFIG_FILE: &str = "config/Custom/CustomMailManager.ini";
pub const SCHEME_BUFFER_CONFIG_FILE: &str = "config/Custom/SchemeBuffer.ini";
pub const SAYUNE_FOR_ALL_CONFIG_FILE: &str = "config/Custom/SayuneForAll.ini";
pub const FIND_PVP_CONFIG_FILE: &str = "config/Custom/FindPvP.ini";
pub const PASSWORD_CHANGE_CONFIG_FILE: &str = "config/Custom/PasswordChange.ini";
pub const CLIENT_UI_FEATURES_CONFIG_FILE: &str = "config/Custom/ClientUiFeatures.ini";
pub const STARTING_LOCATION_CONFIG_FILE: &str = "config/Custom/StartingLocation.ini";
pub const STARTING_TITLE_CONFIG_FILE: &str = "config/Custom/StartingTitle.ini";
pub const TRANSMOG_CONFIG_FILE: &str = "config/Custom/Transmog.ini";

/// `Custom/Transmog.ini` — the Transmog NPC and the appearance collection
/// (off here).
#[derive(Debug, Clone, Default)]
pub struct TransmogConfig {
    /// `TransmogEnabled`.
    pub enabled: bool,
    /// `TransmogShareAccount` — the collection belongs to the account.
    pub share_account: bool,
    /// `TransmogApplyCost` / `TransmogRemoveCost` — adena.
    pub apply_cost: i64,
    pub remove_cost: i64,
    /// `TransmogBannedItemIds`.
    pub banned_item_ids: std::collections::HashSet<i32>,
}

impl TransmogConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, TRANSMOG_CONFIG_FILE);
        Self {
            enabled: p.get_bool("TransmogEnabled", false),
            share_account: p.get_bool("TransmogShareAccount", false),
            apply_cost: p.get_int("TransmogApplyCost", 0) as i64,
            remove_cost: p.get_int("TransmogRemoveCost", 0) as i64,
            banned_item_ids: ids(&p, "TransmogBannedItemIds"),
        }
    }
}

pub const WEDDING_CONFIG_FILE: &str = "config/Custom/Wedding.ini";

/// `Custom/Wedding.ini` (Java `WeddingConfig`) — engagement, the Wedding
/// Manager and the voiced `.engage`/`.divorce`/`.gotolove` (off here).
#[derive(Debug, Clone)]
pub struct WeddingConfig {
    /// `AllowWedding`.
    pub enabled: bool,
    /// `WeddingPrice` — adena, from each partner.
    pub price: i64,
    /// `WeddingPunishInfidelity`.
    pub punish_infidelity: bool,
    /// `WeddingTeleport` — `.gotolove`.
    pub teleport: bool,
    /// `WeddingTeleportPrice` — adena.
    pub teleport_price: i64,
    /// `WeddingTeleportDuration` — seconds.
    pub teleport_duration: i32,
    /// `WeddingAllowSameSex`.
    pub same_sex: bool,
    /// `WeddingFormalWear`.
    pub formal_wear: bool,
    /// `WeddingDivorceCosts` — percent of the divorcer's adena.
    pub divorce_costs: i64,
}

impl Default for WeddingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            price: 250_000_000,
            punish_infidelity: true,
            teleport: true,
            teleport_price: 50_000,
            teleport_duration: 60,
            same_sex: false,
            formal_wear: true,
            divorce_costs: 20,
        }
    }
}

impl WeddingConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, WEDDING_CONFIG_FILE);
        let d = Self::default();
        Self {
            enabled: p.get_bool("AllowWedding", d.enabled),
            price: p.get_int("WeddingPrice", d.price as i32) as i64,
            punish_infidelity: p.get_bool("WeddingPunishInfidelity", d.punish_infidelity),
            teleport: p.get_bool("WeddingTeleport", d.teleport),
            teleport_price: p.get_int("WeddingTeleportPrice", d.teleport_price as i32) as i64,
            teleport_duration: p.get_int("WeddingTeleportDuration", d.teleport_duration),
            same_sex: p.get_bool("WeddingAllowSameSex", d.same_sex),
            formal_wear: p.get_bool("WeddingFormalWear", d.formal_wear),
            divorce_costs: p.get_int("WeddingDivorceCosts", d.divorce_costs as i32) as i64,
        }
    }
}

pub const FAKE_PLAYERS_CONFIG_FILE: &str = "config/Custom/FakePlayers.ini";

/// `Custom/FakePlayers.ini` (Java `FakePlayersConfig`) — NPCs drawn and
/// answering as players (off here). Every key defaults to `false` in Java.
#[derive(Debug, Clone, Default)]
pub struct FakePlayersConfig {
    /// `EnableFakePlayers`.
    pub enabled: bool,
    /// `FakePlayerChat` — whispers get answers.
    pub chat: bool,
    /// `FakePlayerUseShots`.
    pub use_shots: bool,
    /// `FakePlayerKillsRewardPvP`.
    pub kill_pvp: bool,
    /// `FakePlayerUnflaggedKillsKarma`.
    pub kill_karma: bool,
    /// `FakePlayerAutoAttackable`.
    pub auto_attackable: bool,
    /// `FakePlayerAggroMonsters`.
    pub aggro_monsters: bool,
    /// `FakePlayerAggroPlayers`.
    pub aggro_players: bool,
    /// `FakePlayerAggroFPC`.
    pub aggro_fpc: bool,
    /// `FakePlayerCanDropItems`.
    pub can_drop_items: bool,
    /// `FakePlayerCanPickup`.
    pub can_pickup: bool,
}

impl FakePlayersConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, FAKE_PLAYERS_CONFIG_FILE);
        Self {
            enabled: p.get_bool("EnableFakePlayers", false),
            chat: p.get_bool("FakePlayerChat", false),
            use_shots: p.get_bool("FakePlayerUseShots", false),
            kill_pvp: p.get_bool("FakePlayerKillsRewardPvP", false),
            kill_karma: p.get_bool("FakePlayerUnflaggedKillsKarma", false),
            auto_attackable: p.get_bool("FakePlayerAutoAttackable", false),
            aggro_monsters: p.get_bool("FakePlayerAggroMonsters", false),
            aggro_players: p.get_bool("FakePlayerAggroPlayers", false),
            aggro_fpc: p.get_bool("FakePlayerAggroFPC", false),
            can_drop_items: p.get_bool("FakePlayerCanDropItems", false),
            can_pickup: p.get_bool("FakePlayerCanPickup", false),
        }
    }
}

/// `Custom/StartingLocation.ini` and `Custom/StartingTitle.ini` — where a new
/// character is created and the title it starts with (both off here).
#[derive(Debug, Clone)]
pub struct StartingConfig {
    /// `CustomStartingLocation`.
    pub custom_location: bool,
    /// `CustomStartingLocX` / `Y` / `Z`.
    pub location: (i32, i32, i32),
    /// `EnableStartingTitle`.
    pub custom_title: bool,
    /// `StartingTitle`.
    pub title: String,
}

impl Default for StartingConfig {
    fn default() -> Self {
        Self {
            custom_location: false,
            location: (50821, 186527, -3625),
            custom_title: false,
            title: "Newbie".to_string(),
        }
    }
}

impl StartingConfig {
    pub fn load_from(root: &str) -> Self {
        let loc = PropertiesParser::load_rel(root, STARTING_LOCATION_CONFIG_FILE);
        let title = PropertiesParser::load_rel(root, STARTING_TITLE_CONFIG_FILE);
        let d = Self::default();
        Self {
            custom_location: loc.get_bool("CustomStartingLocation", d.custom_location),
            location: (
                loc.get_int("CustomStartingLocX", d.location.0),
                loc.get_int("CustomStartingLocY", d.location.1),
                loc.get_int("CustomStartingLocZ", d.location.2),
            ),
            custom_title: title.get_bool("EnableStartingTitle", d.custom_title),
            title: title.get_string("StartingTitle", &d.title),
        }
    }
}

/// `Custom/ClientUiFeatures.ini` (Java `ClientUiFeaturesConfig`) — the optional
/// client windows `EnterWorld` unlocks with `ExUiFeatures`. This dist sets the
/// Damage Meter bit (32).
#[derive(Debug, Clone, Default)]
pub struct ClientUiFeaturesConfig {
    /// `ClientUiFeatureFlags` (Java default 0): the `ExUiFeatures` bit mask.
    pub flags: i64,
    /// `DamageMeterStopDelay` (seconds in the file, kept in ms like Java's
    /// `* 1000L`): how long a closed meter keeps recording without the keep
    /// recording option.
    pub damage_meter_stop_delay_ms: i64,
}

impl ClientUiFeaturesConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, CLIENT_UI_FEATURES_CONFIG_FILE);
        Self {
            flags: p.get_long("ClientUiFeatureFlags", 0),
            damage_meter_stop_delay_ms: i64::from(p.get_int("DamageMeterStopDelay", 0)) * 1000,
        }
    }
}

/// `Custom/CustomMailManager.ini` — the inbound `custom_mail` table poll.
#[derive(Debug, Clone)]
pub struct CustomMailConfig {
    /// `CustomMailManagerEnabled` (**True** here).
    pub enabled: bool,
    /// `DatabaseQueryDelay` (30) — seconds between polls. Java multiplies it by
    /// 1000 for its millisecond scheduler; kept in seconds here.
    pub query_delay_secs: i32,
}

impl Default for CustomMailConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            query_delay_secs: 30,
        }
    }
}

impl CustomMailConfig {
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let p = PropertiesParser::load_rel(root, CUSTOM_MAIL_MANAGER_CONFIG_FILE);
        Self {
            enabled: p.get_bool("CustomMailManagerEnabled", d.enabled),
            query_delay_secs: p.get_int("DatabaseQueryDelay", d.query_delay_secs),
        }
    }
}

/// `Custom/AllowedPlayerRaces.ini` — which races and class families may be
/// created. Everything is `True` on this dist, so the gate is a no-op today;
/// it is ported because an operator flipping one off is exactly the
/// "explicitly enables" case, and a missing gate would silently ignore them.
#[derive(Debug, Clone)]
pub struct AllowedRacesConfig {
    /// Indexed like [`RACE_IDS`]. Java's own defaults are all `true`.
    races: [bool; 8],
    /// `AllowDeathKnight` … `AllowSamurai`: the class-family flags Java checks
    /// by category after the race `switch` (`lobby::creation_allowed`).
    pub death_knight: bool,
    pub vanguard: bool,
    pub assassin: bool,
    pub warg: bool,
    pub blood_rose: bool,
    pub samurai: bool,
}

/// The `Race` ids [`AllowedRacesConfig`] has a flag for: human, elf, dark
/// elf, orc, dwarf, kamael, sylph and high elf.
const RACE_IDS: [i32; 8] = [0, 1, 2, 3, 4, 5, 30, 31];

impl Default for AllowedRacesConfig {
    fn default() -> Self {
        Self {
            races: [true; 8],
            death_knight: true,
            vanguard: true,
            assassin: true,
            warg: true,
            blood_rose: true,
            samurai: true,
        }
    }
}

impl AllowedRacesConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            ALLOWED_PLAYER_RACES_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            races: [
                p.get_bool("AllowHuman", true),
                p.get_bool("AllowElf", true),
                p.get_bool("AllowDarkElf", true),
                p.get_bool("AllowOrc", true),
                p.get_bool("AllowDwarf", true),
                p.get_bool("AllowKamael", true),
                p.get_bool("AllowSylph", true),
                p.get_bool("AllowHighElf", true),
            ],
            death_knight: p.get_bool("AllowDeathKnight", true),
            vanguard: p.get_bool("AllowVanguard", true),
            assassin: p.get_bool("AllowAssassin", true),
            warg: p.get_bool("AllowWarg", true),
            blood_rose: p.get_bool("AllowBloodRose", true),
            samurai: p.get_bool("AllowSamurai", true),
        }
    }

    /// Test seam: build a config with an explicit race allow-list, indexed
    /// like [`RACE_IDS`].
    pub fn with_allowed_for_test(races: [bool; 8]) -> Self {
        Self {
            races,
            ..Self::default()
        }
    }

    /// Whether `race` (a Java `Race` id) may be created. A race without a flag
    /// is allowed — Java's `switch` has no `default` arm that refuses, so a
    /// race it does not name falls through to creation.
    pub fn allows(&self, race: i32) -> bool {
        RACE_IDS
            .iter()
            .position(|&r| r == race)
            .is_none_or(|i| self.races[i])
    }
}

/// `Custom/Banking.ini` — the `.deposit` / `.withdraw` voiced commands that
/// swap adena for goldbars at a fixed rate.
#[derive(Debug, Clone)]
pub struct BankingConfig {
    /// `BankingEnabled` (**True** here; Java's default is false).
    pub enabled: bool,
    /// `BankingGoldbarCount` — goldbars one deposit yields (1 here).
    pub goldbars: i64,
    /// `BankingAdenaCount` — adena one deposit costs (1 000 000 000 here).
    pub adena: i64,
    /// `BankingAutoConvert` — `custom/BankingAutoConvert` turns adena over
    /// the limit into goldbars as it arrives (False here).
    pub auto_convert: bool,
    /// `BankingAutoConvertAdenaLimit` (51 000 000 000 here).
    pub auto_convert_adena_limit: i64,
}

impl Default for BankingConfig {
    fn default() -> Self {
        // Java `Config`'s defaults for an absent file.
        Self {
            enabled: false,
            goldbars: 1,
            adena: 500_000_000,
            auto_convert: false,
            auto_convert_adena_limit: 51_000_000_000,
        }
    }
}

impl BankingConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, BANKING_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("BankingEnabled", d.enabled),
            goldbars: p.get_long("BankingGoldbarCount", d.goldbars),
            adena: p.get_long("BankingAdenaCount", d.adena),
            auto_convert: p.get_bool("BankingAutoConvert", d.auto_convert),
            auto_convert_adena_limit: p
                .get_long("BankingAutoConvertAdenaLimit", d.auto_convert_adena_limit),
        }
    }
}

/// `Custom/Rebirth.ini` (Java `RebirthConfig`): the rebirth NPC's terms, its
/// skill pools and its effects. Off on this dist.
#[derive(Debug, Clone)]
pub struct RebirthConfig {
    /// `RebirthAllow`.
    pub allow: bool,
    /// `RebirthMin` — the level a rebirth needs.
    pub min_level: i32,
    /// `RebirthMaxCount`.
    pub max_count: i32,
    /// `RebirthInheritSkillsToSubclasses`.
    pub inherit_skills_to_subclasses: bool,
    /// `RebirthDeleteAllSkills`.
    pub delete_all_skills: bool,
    /// `RebirthSkillDeleteWhitelist` — skill ids kept through the deletion.
    pub skill_delete_whitelist: std::collections::HashSet<i32>,
    /// `RebirthDeleteProtectedSkillGroups`, upper-cased.
    pub delete_protected_skill_groups: std::collections::HashSet<String>,
    /// `RebirthDeleteRestoreTemporarySkills`.
    pub delete_restore_temporary_skills: bool,
    /// `RebirthItemId` / `RebirthItemAmount` — the rebirth's price.
    pub item_id: i32,
    pub item_amount: i32,
    /// `RebirthMaxSelectedSkills`.
    pub max_selected_skills: i32,
    /// `RebirthRewardItemId` / `RebirthRewardItemAmount` — the tokens.
    pub reward_item_id: i32,
    pub reward_item_amount: i32,
    /// `RebirthSkillRefundMode`, trimmed and upper-cased: `FULL`, `MID`, or
    /// anything else for none.
    pub skill_refund_mode: String,
    /// `RebirthMageSkills` / `RebirthFighterSkills`: `id,level,cost` entries,
    /// kept raw as Java keeps them.
    pub mage_skills: Vec<String>,
    pub fighter_skills: Vec<String>,
    pub finish_social_id: i32,
    pub finish_effect_skill_id: i32,
    pub finish_effect_skill_level: i32,
    pub select_social_id: i32,
    pub select_effect_skill_id: i32,
    pub select_effect_skill_level: i32,
    pub screen_message_enabled: bool,
    pub screen_message: String,
    /// `RebirthScreenMessagePosition`, trimmed and upper-cased.
    pub screen_message_position: String,
    pub screen_message_time: i32,
    pub global_announcement_enabled: bool,
    pub global_announcement: String,
    pub global_announcement_critical: bool,
}

impl Default for RebirthConfig {
    fn default() -> Self {
        Self::from_parser(&PropertiesParser::from_content(REBIRTH_CONFIG_FILE, ""))
    }
}

impl RebirthConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, REBIRTH_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        // `parseSkillList`: `split(";")` of a non-blank value, entries kept
        // as they are.
        let skill_list = |key: &str| {
            let v = p.get_string(key, "");
            if v.trim().is_empty() {
                Vec::new()
            } else {
                v.split(';').map(str::to_string).collect()
            }
        };
        Self {
            allow: p.get_bool("RebirthAllow", true),
            min_level: p.get_int("RebirthMin", 80),
            max_count: p.get_int("RebirthMaxCount", 3),
            inherit_skills_to_subclasses: p.get_bool("RebirthInheritSkillsToSubclasses", true),
            delete_all_skills: p.get_bool("RebirthDeleteAllSkills", true),
            skill_delete_whitelist: ids(p, "RebirthSkillDeleteWhitelist"),
            delete_protected_skill_groups: p
                .get_string("RebirthDeleteProtectedSkillGroups", "")
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_uppercase)
                .collect(),
            delete_restore_temporary_skills: p
                .get_bool("RebirthDeleteRestoreTemporarySkills", true),
            item_id: p.get_int("RebirthItemId", 57),
            item_amount: p.get_int("RebirthItemAmount", 3000),
            max_selected_skills: p.get_int("RebirthMaxSelectedSkills", 3),
            reward_item_id: p.get_int("RebirthRewardItemId", 57),
            reward_item_amount: p.get_int("RebirthRewardItemAmount", 1),
            skill_refund_mode: p
                .get_string("RebirthSkillRefundMode", "MID")
                .trim()
                .to_uppercase(),
            mage_skills: skill_list("RebirthMageSkills"),
            fighter_skills: skill_list("RebirthFighterSkills"),
            finish_social_id: p.get_int("RebirthFinishSocialId", 3),
            finish_effect_skill_id: p.get_int("RebirthFinishEffectSkillId", 2024),
            finish_effect_skill_level: p.get_int("RebirthFinishEffectSkillLevel", 1),
            select_social_id: p.get_int("RebirthSelectSocialId", 3),
            select_effect_skill_id: p.get_int("RebirthSelectEffectSkillId", 2024),
            select_effect_skill_level: p.get_int("RebirthSelectEffectSkillLevel", 1),
            screen_message_enabled: p.get_bool("RebirthScreenMessageEnabled", true),
            screen_message: p.get_string(
                "RebirthScreenMessage",
                "Congratulations %player%! Rebirth status acquired. [%rebirth_count%/%max_rebirth%]",
            ),
            screen_message_position: p
                .get_string("RebirthScreenMessagePosition", "TOP_CENTER")
                .trim()
                .to_uppercase(),
            screen_message_time: p.get_int("RebirthScreenMessageTime", 5000),
            global_announcement_enabled: p.get_bool("RebirthGlobalAnnouncementEnabled", true),
            global_announcement: p.get_string(
                "RebirthGlobalAnnouncement",
                "Player %player% has reached Rebirth %rebirth_count% of %max_rebirth%!",
            ),
            global_announcement_critical: p.get_bool("RebirthGlobalAnnouncementCritical", false),
        }
    }
}

/// A comma-separated id list; blank entries are skipped, as Java's
/// `if (!id.isEmpty()) add(Integer.parseInt(id.trim()))` does.
fn ids(p: &PropertiesParser, key: &str) -> std::collections::HashSet<i32> {
    p.get_string(key, "")
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect()
}

/// `Custom/BossAnnouncements.ini` — the server-wide "X has spawned!" lines.
/// Every flag ships `false` on this dist, so the whole feature is off; only
/// the spawn arm is ported (the defeat arm waits until a flag needs it).
#[derive(Debug, Clone, Default)]
pub struct BossAnnouncementsConfig {
    pub raidboss_spawn: bool,
    pub raidboss_defeat: bool,
    pub raidboss_instance: bool,
    pub grandboss_spawn: bool,
    pub grandboss_defeat: bool,
    pub grandboss_instance: bool,
    /// `RaidbossExcludedFromSpawnAnnouncements` /
    /// `RaidbossExcludedFromDefeatAnnouncements` — npc ids never announced.
    /// Both empty here.
    pub excluded_from_spawn: std::collections::HashSet<i32>,
    pub excluded_from_defeat: std::collections::HashSet<i32>,
}

impl BossAnnouncementsConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            BOSS_ANNOUNCEMENTS_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            raidboss_spawn: p.get_bool("RaidBossSpawnAnnouncements", false),
            raidboss_defeat: p.get_bool("RaidBossDefeatAnnouncements", false),
            raidboss_instance: p.get_bool("RaidBossInstanceAnnouncements", false),
            grandboss_spawn: p.get_bool("GrandBossSpawnAnnouncements", false),
            grandboss_defeat: p.get_bool("GrandBossDefeatAnnouncements", false),
            grandboss_instance: p.get_bool("GrandBossInstanceAnnouncements", false),
            excluded_from_spawn: ids(p, "RaidbossExcludedFromSpawnAnnouncements"),
            excluded_from_defeat: ids(p, "RaidbossExcludedFromDefeatAnnouncements"),
        }
    }
}

/// `Custom/OnlineInfo.ini` + `Custom/PrivateStoreRange.ini` +
/// `Custom/WalkerBotProtection.ini` + `Custom/FindPvP.ini` +
/// `Custom/PasswordChange.ini` — one key each.
#[derive(Debug, Clone)]
pub struct CustomMiscConfig {
    /// `EnableOnlineCommand` — the `.online` player count.
    pub online_command: bool,
    /// `ShopMinRangeFromPlayer` (50) — how close another **seated** player may
    /// be when you open a private store. Java reads it through
    /// `Player.getMinShopDistance`, which returns it only while sitting, so it
    /// spaces shops out rather than blocking on any bystander.
    pub shop_min_range_from_player: i32,
    /// `ShopMinRangeFromNpc` (100) — the same distance from any NPC.
    pub shop_min_range_from_npc: i32,
    /// `L2WalkerProtection` — refuse a whisper whose text opens with an
    /// L2Walker bot-client command, and punish the sender.
    pub walker_protection: bool,
    /// `SchemeBuffer.ini`'s `BufferMaxSchemesPerChar` (4 here) — the
    /// community board's scheme cap.
    pub buffer_max_schemes: usize,
    /// `BufferItemId` (57) / `BufferStaticCostPerBuff` (-1, i.e. per-buff
    /// prices) — the SchemeBuffer NPC's fee. Read but inert: that NPC's
    /// dialog is not ported.
    pub buffer_item_id: i32,
    pub buffer_static_cost_per_buff: i32,
    /// `SayuneForAll.ini`'s `FreeJumpsForAll`. Essence's Java comments out the
    /// Awakened alternative, so this is the only way into a Sayune jump. False
    /// on this dist.
    pub free_jumps_for_all: bool,
    /// `FindPvP.ini`'s `EnableFindPvP` — the `FindPvP` bypass. False on this
    /// dist.
    pub find_pvp: bool,
    /// `PasswordChange.ini`'s `AllowChangePassword` — the `.changepassword`
    /// voiced command. False on this dist.
    pub allow_change_password: bool,
}

impl Default for CustomMiscConfig {
    fn default() -> Self {
        // Java's defaults for absent files.
        Self {
            online_command: false,
            shop_min_range_from_player: 50,
            shop_min_range_from_npc: 100,
            walker_protection: false,
            buffer_max_schemes: 4,
            buffer_item_id: 57,
            buffer_static_cost_per_buff: -1,
            free_jumps_for_all: false,
            find_pvp: false,
            allow_change_password: false,
        }
    }
}

impl CustomMiscConfig {
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let online = PropertiesParser::load_rel(root, ONLINE_INFO_CONFIG_FILE);
        let shop = PropertiesParser::load_rel(root, PRIVATE_STORE_RANGE_CONFIG_FILE);
        let walker = PropertiesParser::load_rel(root, WALKER_BOT_PROTECTION_CONFIG_FILE);
        let buffer = PropertiesParser::load_rel(root, SCHEME_BUFFER_CONFIG_FILE);
        let sayune = PropertiesParser::load_rel(root, SAYUNE_FOR_ALL_CONFIG_FILE);
        let find_pvp = PropertiesParser::load_rel(root, FIND_PVP_CONFIG_FILE);
        let password = PropertiesParser::load_rel(root, PASSWORD_CHANGE_CONFIG_FILE);
        Self {
            online_command: online.get_bool("EnableOnlineCommand", d.online_command),
            shop_min_range_from_player: shop
                .get_int("ShopMinRangeFromPlayer", d.shop_min_range_from_player),
            shop_min_range_from_npc: shop.get_int("ShopMinRangeFromNpc", d.shop_min_range_from_npc),
            walker_protection: walker.get_bool("L2WalkerProtection", d.walker_protection),
            buffer_max_schemes: buffer
                .get_int("BufferMaxSchemesPerChar", d.buffer_max_schemes as i32)
                .max(0) as usize,
            buffer_item_id: buffer.get_int("BufferItemId", d.buffer_item_id),
            buffer_static_cost_per_buff: buffer
                .get_int("BufferStaticCostPerBuff", d.buffer_static_cost_per_buff),
            free_jumps_for_all: sayune.get_bool("FreeJumpsForAll", d.free_jumps_for_all),
            find_pvp: find_pvp.get_bool("EnableFindPvP", d.find_pvp),
            allow_change_password: password
                .get_bool("AllowChangePassword", d.allow_change_password),
        }
    }
}

/// Java `Say2.WALKER_COMMAND_LIST` — the L2Walker bot client announces itself
/// by whispering these verbs, so a whisper *starting with* one is taken as
/// proof of an emulator rather than a player typing.
pub const WALKER_COMMAND_LIST: [&str; 8] = [
    "USESKILL", "USEITEM", "BUYITEM", "SELLITEM", "SAVEITEM", "LOADITEM", "MSG", "SET",
];

#[cfg(test)]
mod tests {
    use super::*;

    const DIST: &str = crate::data::DIST_GAME;

    /// The dist's values, which are the specification.
    #[test]
    fn dist_values_load() {
        let banking = BankingConfig::load_from(DIST);
        assert!(!banking.enabled, "BankingEnabled = False");
        assert_eq!(banking.goldbars, 1);
        assert_eq!(banking.adena, 500_000_000);

        let misc = CustomMiscConfig::load_from(DIST);
        assert!(!misc.online_command, "EnableOnlineCommand = False");
        assert!(!misc.walker_protection, "L2WalkerProtection = False");
        assert_eq!(misc.shop_min_range_from_player, 50);
        assert_eq!(misc.shop_min_range_from_npc, 100);
        assert_eq!(misc.buffer_max_schemes, 4, "BufferMaxSchemesPerChar = 4");
        assert_eq!(misc.buffer_item_id, 57);
        assert_eq!(misc.buffer_static_cost_per_buff, -1);

        let boss = BossAnnouncementsConfig::load_from(DIST);
        assert!(
            !boss.raidboss_spawn && !boss.grandboss_spawn,
            "spawn lines off"
        );
        assert!(
            !boss.raidboss_defeat && !boss.grandboss_defeat,
            "defeat lines off"
        );

        let races = AllowedRacesConfig::load_from(DIST);
        assert!(
            RACE_IDS.iter().all(|&r| races.allows(r)),
            "every race is allowed on this dist"
        );
        assert!(
            races.death_knight
                && races.vanguard
                && races.assassin
                && races.warg
                && races.blood_rose
                && races.samurai,
            "every class family is allowed on this dist"
        );
    }

    /// A race without a flag falls through to allowed — Java's `switch` has
    /// no refusing `default` arm. Ertheia (6) is one now.
    #[test]
    fn an_unknown_race_is_allowed() {
        let races = AllowedRacesConfig::with_allowed_for_test([false; 8]);
        assert!(!races.allows(0));
        assert!(!races.allows(31));
        assert!(races.allows(6), "Essence has no Ertheia arm");
        assert!(races.allows(9), "no arm for it in Java either");
        assert!(races.allows(-1));
    }
}

pub const MERCHANT_ZERO_SELL_PRICE_CONFIG_FILE: &str = "config/Custom/MerchantZeroSellPrice.ini";
pub const SERVER_TIME_CONFIG_FILE: &str = "config/Custom/ServerTime.ini";
pub const FREE_MOUNTS_CONFIG_FILE: &str = "config/Custom/FreeMounts.ini";
pub const SCREEN_WELCOME_MESSAGE_CONFIG_FILE: &str = "config/Custom/ScreenWelcomeMessage.ini";
pub const CUSTOM_DEPOSITABLE_ITEMS_CONFIG_FILE: &str = "config/Custom/CustomDepositableItems.ini";
pub const NPC_STAT_MULTIPLIERS_CONFIG_FILE: &str = "config/Custom/NpcStatMultipliers.ini";
pub const CANCEL_RETURN_CONFIG_FILE: &str = "config/Custom/CancelReturn.ini";

/// `Custom/MerchantZeroSellPrice.ini`: merchants pay nothing for what they
/// buy, and a refund costs nothing.
#[derive(Debug, Clone, Default)]
pub struct MerchantZeroSellPriceConfig {
    /// `MerchantZeroSellPrice`.
    pub enabled: bool,
}

impl MerchantZeroSellPriceConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, MERCHANT_ZERO_SELL_PRICE_CONFIG_FILE);
        Self {
            enabled: p.get_bool("MerchantZeroSellPrice", false),
        }
    }
}

/// `Custom/ServerTime.ini`: the `/time` command's extra "Server time is"
/// line.
#[derive(Debug, Clone, Default)]
pub struct ServerTimeConfig {
    /// `DisplayServerTime`.
    pub display: bool,
}

impl ServerTimeConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, SERVER_TIME_CONFIG_FILE);
        Self {
            display: p.get_bool("DisplayServerTime", false),
        }
    }
}

/// `Custom/FreeMounts.ini`: `rewardSkills` adds skills 49991 and 49992,
/// unsaved.
#[derive(Debug, Clone, Default)]
pub struct FreeMountsConfig {
    /// `EnableFreeStrider`.
    pub strider: bool,
    /// `EnableFreeWyvern`.
    pub wyvern: bool,
}

impl FreeMountsConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, FREE_MOUNTS_CONFIG_FILE);
        Self {
            strider: p.get_bool("EnableFreeStrider", false),
            wyvern: p.get_bool("EnableFreeWyvern", false),
        }
    }
}

/// `Custom/ScreenWelcomeMessage.ini`: a screen message at enter world.
#[derive(Debug, Clone)]
pub struct ScreenWelcomeMessageConfig {
    /// `ScreenWelcomeMessageEnable`.
    pub enabled: bool,
    /// `ScreenWelcomeMessageText`.
    pub text: String,
    /// `ScreenWelcomeMessageTime`, read in seconds and kept in millis.
    pub time_ms: i32,
}

impl Default for ScreenWelcomeMessageConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            text: "Welcome to our server!".to_string(),
            time_ms: 10_000,
        }
    }
}

impl ScreenWelcomeMessageConfig {
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let p = PropertiesParser::load_rel(root, SCREEN_WELCOME_MESSAGE_CONFIG_FILE);
        Self {
            enabled: p.get_bool("ScreenWelcomeMessageEnable", d.enabled),
            text: p.get_string("ScreenWelcomeMessageText", &d.text),
            time_ms: p.get_int("ScreenWelcomeMessageTime", 10).wrapping_mul(1000),
        }
    }
}

/// `Custom/CustomDepositableItems.ini`: with it on, every item but a quest
/// item (any item, with `DepositableQuestItems`) is depositable, whatever
/// its `is_depositable`.
#[derive(Debug, Clone, Default)]
pub struct CustomDepositableItemsConfig {
    /// `CustomDepositableEnabled`.
    pub enabled: bool,
    /// `DepositableQuestItems`.
    pub quest_items: bool,
}

impl CustomDepositableItemsConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, CUSTOM_DEPOSITABLE_ITEMS_CONFIG_FILE);
        Self {
            enabled: p.get_bool("CustomDepositableEnabled", false),
            quest_items: p.get_bool("DepositableQuestItems", false),
        }
    }
}

/// One NPC kind's multipliers in `Custom/NpcStatMultipliers.ini`.
#[derive(Debug, Clone, Copy)]
pub struct NpcMultipliers {
    pub hp: f64,
    pub mp: f64,
    pub p_atk: f64,
    pub m_atk: f64,
    pub p_def: f64,
    pub m_def: f64,
    pub aggro_range: f64,
    pub clan_help_range: f64,
}

impl Default for NpcMultipliers {
    fn default() -> Self {
        Self {
            hp: 1.0,
            mp: 1.0,
            p_atk: 1.0,
            m_atk: 1.0,
            p_def: 1.0,
            m_def: 1.0,
            aggro_range: 1.0,
            clan_help_range: 1.0,
        }
    }
}

/// `Custom/NpcStatMultipliers.ini`: base stat multipliers by NPC type,
/// applied as the templates load.
#[derive(Debug, Clone, Default)]
pub struct NpcStatMultipliersConfig {
    /// `EnableNpcStatMultipliers`.
    pub enabled: bool,
    /// `Monster*`.
    pub monster: NpcMultipliers,
    /// `Raidboss*`, for `RaidBoss` and `GrandBoss`.
    pub raidboss: NpcMultipliers,
    /// `Guard*`.
    pub guard: NpcMultipliers,
    /// `Defender*`.
    pub defender: NpcMultipliers,
}

impl NpcStatMultipliersConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, NPC_STAT_MULTIPLIERS_CONFIG_FILE);
        // `getDouble`: read as f64.
        let double = |key: &str| p.get_string(key, "").trim().parse::<f64>().unwrap_or(1.0);
        let kind = |prefix: &str| NpcMultipliers {
            hp: double(&format!("{prefix}HP")),
            mp: double(&format!("{prefix}MP")),
            p_atk: double(&format!("{prefix}PAtk")),
            m_atk: double(&format!("{prefix}MAtk")),
            p_def: double(&format!("{prefix}PDef")),
            m_def: double(&format!("{prefix}MDef")),
            aggro_range: double(&format!("{prefix}AggroRange")),
            clan_help_range: double(&format!("{prefix}ClanHelpRange")),
        };
        Self {
            enabled: p.get_bool("EnableNpcStatMultipliers", false),
            monster: kind("Monster"),
            raidboss: kind("Raidboss"),
            guard: kind("Guard"),
            defender: kind("Defender"),
        }
    }

    /// The multipliers for a template `type`, if Java scales that type.
    pub fn for_type(&self, type_name: &str) -> Option<&NpcMultipliers> {
        match type_name {
            "Monster" => Some(&self.monster),
            "RaidBoss" | "GrandBoss" => Some(&self.raidboss),
            "Guard" => Some(&self.guard),
            "Defender" => Some(&self.defender),
            _ => None,
        }
    }
}

/// `Custom/CancelReturn.ini`: the buffs `DispelAll`, `DispelByCategory` and
/// `DispelBySlotProbability` take come back after a while.
#[derive(Debug, Clone)]
pub struct CancelReturnConfig {
    /// `CancelReturn`.
    pub enabled: bool,
    /// `ReturnMonster`: a cancel cast by a monster or a raid returns.
    pub mob: bool,
    /// `ReturnPlayer`: a cancel cast by a player returns.
    pub player: bool,
    /// `ReturnPlayerOlys`: a cancel on a player in an Olympiad match returns.
    pub player_olys: bool,
    /// `TimeToReturn`, read in seconds and kept in millis.
    pub time_ms: i32,
}

impl Default for CancelReturnConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mob: true,
            player: true,
            player_olys: false,
            time_ms: 10_000,
        }
    }
}

impl CancelReturnConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, CANCEL_RETURN_CONFIG_FILE);
        Self {
            enabled: p.get_bool("CancelReturn", false),
            mob: p.get_bool("ReturnMonster", true),
            player: p.get_bool("ReturnPlayer", true),
            player_olys: p.get_bool("ReturnPlayerOlys", false),
            time_ms: p.get_int("TimeToReturn", 10).wrapping_mul(1000),
        }
    }
}
