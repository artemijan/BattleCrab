use commons::config::{IniSection, PropertiesParser, list_entry};
use commons::ini_settings;

pub const ONLINE_INFO_CONFIG_FILE: &str = "config/Custom/OnlineInfo.ini";
pub const PRIVATE_STORE_RANGE_CONFIG_FILE: &str = "config/Custom/PrivateStoreRange.ini";
pub const WALKER_BOT_PROTECTION_CONFIG_FILE: &str = "config/Custom/WalkerBotProtection.ini";
pub const SCHEME_BUFFER_CONFIG_FILE: &str = "config/Custom/SchemeBuffer.ini";
pub const SAYUNE_FOR_ALL_CONFIG_FILE: &str = "config/Custom/SayuneForAll.ini";
pub const FAKE_PLAYERS_CONFIG_FILE: &str = "config/Custom/FakePlayers.ini";
pub const PASSWORD_CHANGE_CONFIG_FILE: &str = "config/Custom/PasswordChange.ini";
pub const PVP_ANNOUNCE_CONFIG_FILE: &str = "config/Custom/PvpAnnounce.ini";
pub const FACTION_SYSTEM_CONFIG_FILE: &str = "config/Custom/FactionSystem.ini";
pub const STARTING_LOCATION_CONFIG_FILE: &str = "config/Custom/StartingLocation.ini";

#[derive(Debug, Clone)]
pub struct CustomMailConfig {
    pub enabled: bool,
    /// Seconds, not milliseconds.
    pub query_delay_secs: i32,
}

ini_settings!(CustomMailConfig, "config/Custom/CustomMailManager.ini", {
    enabled: get_bool("CustomMailManagerEnabled", false),
    query_delay_secs: get_int("DatabaseQueryDelay", 30),
});

#[derive(Debug, Clone)]
pub struct AllowedRacesConfig {
    /// Indexed by race id: 0 human, 1 elf, 2 dark elf, 3 orc, 4 dwarf, 5
    /// kamael, 6 ertheia.
    allowed: [bool; 7],
}

impl Default for AllowedRacesConfig {
    fn default() -> Self {
        Self { allowed: [true; 7] }
    }
}

impl AllowedRacesConfig {
    #[must_use]
    pub fn with_allowed_for_test(allowed: [bool; 7]) -> Self {
        Self { allowed }
    }

    /// An unknown race id is allowed.
    #[must_use]
    pub fn allows(&self, race: i32) -> bool {
        usize::try_from(race)
            .ok()
            .and_then(|i| self.allowed.get(i).copied())
            .unwrap_or(true)
    }
}

impl IniSection for AllowedRacesConfig {
    const FILE: &'static str = "config/Custom/AllowedPlayerRaces.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            allowed: [
                p.get_bool("AllowHuman", true),
                p.get_bool("AllowElf", true),
                p.get_bool("AllowDarkElf", true),
                p.get_bool("AllowOrc", true),
                p.get_bool("AllowDwarf", true),
                p.get_bool("AllowKamael", true),
                p.get_bool("AllowErtheia", true),
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct BankingConfig {
    pub enabled: bool,
    pub goldbars: i64,
    pub adena: i64,
}

ini_settings!(BankingConfig, "config/Custom/Banking.ini", {
    enabled: get_bool("BankingEnabled", false),
    goldbars: get_long("BankingGoldbarCount", 1),
    adena: get_long("BankingAdenaCount", 500_000_000),
});

#[derive(Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of BossAnnouncements.ini"
)]
pub struct BossAnnouncementsConfig {
    pub raidboss_spawn: bool,
    pub raidboss_defeat: bool,
    pub raidboss_instance: bool,
    pub grandboss_spawn: bool,
    pub grandboss_defeat: bool,
    pub grandboss_instance: bool,
    pub excluded_from_spawn: rustc_hash::FxHashSet<i32>,
    pub excluded_from_defeat: rustc_hash::FxHashSet<i32>,
}

impl IniSection for BossAnnouncementsConfig {
    const FILE: &'static str = "config/Custom/BossAnnouncements.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            raidboss_spawn: p.get_bool("RaidBossSpawnAnnouncements", false),
            raidboss_defeat: p.get_bool("RaidBossDefeatAnnouncements", false),
            raidboss_instance: p.get_bool("RaidBossInstanceAnnouncements", false),
            grandboss_spawn: p.get_bool("GrandBossSpawnAnnouncements", false),
            grandboss_defeat: p.get_bool("GrandBossDefeatAnnouncements", false),
            grandboss_instance: p.get_bool("GrandBossInstanceAnnouncements", false),
            excluded_from_spawn: p.get_list("RaidbossExcludedFromSpawnAnnouncements", "", ','),
            excluded_from_defeat: p.get_list("RaidbossExcludedFromDefeatAnnouncements", "", ','),
        }
    }
}

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of the small Custom/*.ini files"
)]
pub struct CustomMiscConfig {
    pub online_command: bool,
    /// Applies only to players who are seated, so it spaces shops out rather
    /// than blocking on any bystander.
    pub shop_min_range_from_player: i32,
    pub shop_min_range_from_npc: i32,
    pub walker_protection: bool,
    pub buffer_max_schemes: usize,
    /// -1 means per-buff prices.
    pub buffer_item_id: i32,
    pub buffer_static_cost_per_buff: i32,
    pub free_jumps_for_all: bool,
    pub fake_players_enabled: bool,
    pub fake_player_chat: bool,
    pub fake_player_use_shots: bool,
    pub fake_player_kill_pvp: bool,
    pub fake_player_kill_karma: bool,
    pub fake_player_auto_attackable: bool,
    pub fake_player_aggro_monsters: bool,
    pub fake_player_aggro_players: bool,
    pub fake_player_aggro_fpc: bool,
    pub fake_player_can_drop_items: bool,
    pub fake_player_can_pickup: bool,
    pub allow_change_password: bool,
    pub announce_pk_pvp: bool,
    pub announce_pk_pvp_normal_message: bool,
    pub announce_pk_msg: String,
    pub announce_pvp_msg: String,
    pub faction_system_enabled: bool,
    pub faction_starting_location: (i32, i32, i32),
    pub faction_manager_location: (i32, i32, i32, i32),
    pub faction_good_base_location: (i32, i32, i32),
    pub faction_evil_base_location: (i32, i32, i32),
    pub faction_guards_enabled: bool,
    pub faction_good_team_name: String,
    pub faction_evil_team_name: String,
    /// `00FF00` / `0000FF` are read as BBGGRR, not RGB.
    pub faction_good_name_color: i32,
    pub faction_evil_name_color: i32,
    pub faction_respawn_at_base: bool,
    pub faction_auto_nobless: bool,
    pub faction_specific_chat: bool,
    pub faction_balance_online_players: bool,
    pub faction_balance_player_exceed_limit: i32,
    pub custom_starting_location_enabled: bool,
    pub custom_starting_location: (i32, i32, i32),
}

impl Default for CustomMiscConfig {
    fn default() -> Self {
        Self {
            online_command: false,
            shop_min_range_from_player: 50,
            shop_min_range_from_npc: 100,
            walker_protection: false,
            buffer_max_schemes: 4,
            buffer_item_id: 57,
            buffer_static_cost_per_buff: -1,
            free_jumps_for_all: false,
            fake_players_enabled: false,
            fake_player_chat: false,
            fake_player_use_shots: false,
            fake_player_kill_pvp: false,
            fake_player_kill_karma: false,
            fake_player_auto_attackable: false,
            fake_player_aggro_monsters: false,
            fake_player_aggro_players: false,
            fake_player_aggro_fpc: false,
            fake_player_can_drop_items: false,
            fake_player_can_pickup: false,
            allow_change_password: false,
            announce_pk_pvp: false,
            announce_pk_pvp_normal_message: true,
            announce_pk_msg: "$killer has slaughtered $target".into(),
            announce_pvp_msg: "$killer has defeated $target".into(),
            faction_system_enabled: false,
            faction_starting_location: (85332, 16199, -1252),
            faction_manager_location: (85712, 15974, -1260, 26808),
            faction_good_base_location: (45306, 48878, -3058),
            faction_evil_base_location: (-44037, -113_283, -237),
            faction_guards_enabled: true,
            faction_good_team_name: "Good".into(),
            faction_evil_team_name: "Evil".into(),
            faction_good_name_color: 0x0000_FF00,
            faction_evil_name_color: 0x0000_00FF,
            faction_respawn_at_base: true,
            faction_auto_nobless: false,
            faction_specific_chat: true,
            faction_balance_online_players: true,
            faction_balance_player_exceed_limit: 20,
            custom_starting_location_enabled: false,
            custom_starting_location: (50821, 186_527, -3625),
        }
    }
}

impl CustomMiscConfig {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let online = PropertiesParser::load_rel(root, ONLINE_INFO_CONFIG_FILE);
        let shop = PropertiesParser::load_rel(root, PRIVATE_STORE_RANGE_CONFIG_FILE);
        let walker = PropertiesParser::load_rel(root, WALKER_BOT_PROTECTION_CONFIG_FILE);
        let buffer = PropertiesParser::load_rel(root, SCHEME_BUFFER_CONFIG_FILE);
        let sayune = PropertiesParser::load_rel(root, SAYUNE_FOR_ALL_CONFIG_FILE);
        let fake = PropertiesParser::load_rel(root, FAKE_PLAYERS_CONFIG_FILE);
        let password = PropertiesParser::load_rel(root, PASSWORD_CHANGE_CONFIG_FILE);
        let announce = PropertiesParser::load_rel(root, PVP_ANNOUNCE_CONFIG_FILE);
        let faction = PropertiesParser::load_rel(root, FACTION_SYSTEM_CONFIG_FILE);
        let start = PropertiesParser::load_rel(root, STARTING_LOCATION_CONFIG_FILE);
        Self {
            online_command: online.get_bool("EnableOnlineCommand", d.online_command),
            shop_min_range_from_player: shop
                .get_int("ShopMinRangeFromPlayer", d.shop_min_range_from_player),
            shop_min_range_from_npc: shop.get_int("ShopMinRangeFromNpc", d.shop_min_range_from_npc),
            walker_protection: walker.get_bool("L2WalkerProtection", d.walker_protection),
            buffer_max_schemes: buffer.get_number("BufferMaxSchemesPerChar", d.buffer_max_schemes),
            buffer_item_id: buffer.get_int("BufferItemId", d.buffer_item_id),
            buffer_static_cost_per_buff: buffer
                .get_int("BufferStaticCostPerBuff", d.buffer_static_cost_per_buff),
            free_jumps_for_all: sayune.get_bool("FreeJumpsForAll", d.free_jumps_for_all),
            fake_players_enabled: fake.get_bool("EnableFakePlayers", d.fake_players_enabled),
            fake_player_chat: fake.get_bool("FakePlayerChat", d.fake_player_chat),
            fake_player_use_shots: fake.get_bool("FakePlayerUseShots", d.fake_player_use_shots),
            fake_player_kill_pvp: fake.get_bool("FakePlayerKillsRewardPvP", d.fake_player_kill_pvp),
            fake_player_kill_karma: fake
                .get_bool("FakePlayerUnflaggedKillsKarma", d.fake_player_kill_karma),
            fake_player_auto_attackable: fake
                .get_bool("FakePlayerAutoAttackable", d.fake_player_auto_attackable),
            fake_player_aggro_monsters: fake
                .get_bool("FakePlayerAggroMonsters", d.fake_player_aggro_monsters),
            fake_player_aggro_players: fake
                .get_bool("FakePlayerAggroPlayers", d.fake_player_aggro_players),
            fake_player_aggro_fpc: fake.get_bool("FakePlayerAggroFPC", d.fake_player_aggro_fpc),
            fake_player_can_drop_items: fake
                .get_bool("FakePlayerCanDropItems", d.fake_player_can_drop_items),
            fake_player_can_pickup: fake.get_bool("FakePlayerCanPickup", d.fake_player_can_pickup),
            allow_change_password: password
                .get_bool("AllowChangePassword", d.allow_change_password),
            announce_pk_pvp: announce.get_bool("AnnouncePkPvP", d.announce_pk_pvp),
            announce_pk_pvp_normal_message: announce.get_bool(
                "AnnouncePkPvPNormalMessage",
                d.announce_pk_pvp_normal_message,
            ),
            announce_pk_msg: announce.get_string("AnnouncePkMsg", &d.announce_pk_msg),
            announce_pvp_msg: announce.get_string("AnnouncePvpMsg", &d.announce_pvp_msg),
            faction_system_enabled: faction
                .get_bool("EnableFactionSystem", d.faction_system_enabled),
            faction_guards_enabled: faction
                .get_bool("EnableFactionGuards", d.faction_guards_enabled),
            faction_good_team_name: faction.get_string("GoodTeamName", &d.faction_good_team_name),
            faction_evil_team_name: faction.get_string("EvilTeamName", &d.faction_evil_team_name),
            faction_starting_location: xyz(location(
                &faction.get_string("StartingLocation", ""),
                no_heading(d.faction_starting_location),
            )),
            faction_manager_location: location(
                &faction.get_string("ManagerSpawnLocation", ""),
                d.faction_manager_location,
            ),
            faction_good_base_location: xyz(location(
                &faction.get_string("GoodBaseLocation", ""),
                no_heading(d.faction_good_base_location),
            )),
            faction_evil_base_location: xyz(location(
                &faction.get_string("EvilBaseLocation", ""),
                no_heading(d.faction_evil_base_location),
            )),
            faction_good_name_color: hex_color(
                &faction.get_string("GoodNameColor", ""),
                d.faction_good_name_color,
            ),
            faction_evil_name_color: hex_color(
                &faction.get_string("EvilNameColor", ""),
                d.faction_evil_name_color,
            ),
            faction_respawn_at_base: faction
                .get_bool("RespawnAtFactionBase", d.faction_respawn_at_base),
            faction_auto_nobless: faction.get_bool("FactionAutoNobless", d.faction_auto_nobless),
            faction_specific_chat: faction.get_bool("EnableFactionChat", d.faction_specific_chat),
            faction_balance_online_players: faction
                .get_bool("BalanceOnlinePlayers", d.faction_balance_online_players),
            faction_balance_player_exceed_limit: faction.get_int(
                "BalancePlayerExceedLimit",
                d.faction_balance_player_exceed_limit,
            ),
            custom_starting_location_enabled: start
                .get_bool("CustomStartingLocation", d.custom_starting_location_enabled),
            custom_starting_location: (
                start.get_int("CustomStartingLocX", d.custom_starting_location.0),
                start.get_int("CustomStartingLocY", d.custom_starting_location.1),
                start.get_int("CustomStartingLocZ", d.custom_starting_location.2),
            ),
        }
    }
}

fn location(raw: &str, default: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let parts: Vec<Option<i32>> = raw
        .split(',')
        .map(|part| list_entry("a location", part))
        .collect();
    match parts.as_slice() {
        [Some(x), Some(y), Some(z)] => (*x, *y, *z, 0),
        [Some(x), Some(y), Some(z), Some(heading), ..] => (*x, *y, *z, *heading),
        _ => default,
    }
}

fn xyz((x, y, z, _): (i32, i32, i32, i32)) -> (i32, i32, i32) {
    (x, y, z)
}

fn no_heading((x, y, z): (i32, i32, i32)) -> (i32, i32, i32, i32) {
    (x, y, z, 0)
}

fn hex_color(raw: &str, default: i32) -> i32 {
    i32::from_str_radix(raw.trim(), 16).unwrap_or(default)
}

pub const WALKER_COMMAND_LIST: [&str; 8] = [
    "USESKILL", "USEITEM", "BUYITEM", "SELLITEM", "SAVEITEM", "LOADITEM", "MSG", "SET",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_takes_an_optional_heading_or_keeps_the_default() {
        let default = (1, 2, 3, 4);
        for (raw, expected, why) in [
            ("10, 20,-30", (10, 20, -30, 0), "no heading is heading 0"),
            ("10,20,-30,400", (10, 20, -30, 400), "with a heading"),
            ("10,20", default, "too short"),
            ("10,x,-30", default, "not a number"),
            ("", default, "missing"),
        ] {
            assert_eq!(location(raw, default), expected, "{why}: {raw:?}");
        }
    }

    #[test]
    fn a_name_color_is_hex_or_keeps_the_default() {
        assert_eq!(hex_color(" 00FF10 ", 7), 0x00_FF_10);
        assert_eq!(hex_color("green", 7), 7);
    }

    #[test]
    fn an_unknown_race_is_allowed() {
        let races = AllowedRacesConfig {
            allowed: [false; 7],
        };
        assert!(!races.allows(0));
        assert!(races.allows(9), "no arm for it in Java either");
        assert!(races.allows(-1));
    }
}
