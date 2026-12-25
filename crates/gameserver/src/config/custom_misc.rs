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
pub const BOSS_ANNOUNCEMENTS_CONFIG_FILE: &str = "config/Custom/BossAnnouncements.ini";
pub const ONLINE_INFO_CONFIG_FILE: &str = "config/Custom/OnlineInfo.ini";
pub const PRIVATE_STORE_RANGE_CONFIG_FILE: &str = "config/Custom/PrivateStoreRange.ini";
pub const WALKER_BOT_PROTECTION_CONFIG_FILE: &str = "config/Custom/WalkerBotProtection.ini";
pub const CUSTOM_MAIL_MANAGER_CONFIG_FILE: &str = "config/Custom/CustomMailManager.ini";
pub const SCHEME_BUFFER_CONFIG_FILE: &str = "config/Custom/SchemeBuffer.ini";
pub const SAYUNE_FOR_ALL_CONFIG_FILE: &str = "config/Custom/SayuneForAll.ini";
pub const FAKE_PLAYERS_CONFIG_FILE: &str = "config/Custom/FakePlayers.ini";
pub const PASSWORD_CHANGE_CONFIG_FILE: &str = "config/Custom/PasswordChange.ini";
pub const PVP_ANNOUNCE_CONFIG_FILE: &str = "config/Custom/PvpAnnounce.ini";
pub const FACTION_SYSTEM_CONFIG_FILE: &str = "config/Custom/FactionSystem.ini";
pub const STARTING_LOCATION_CONFIG_FILE: &str = "config/Custom/StartingLocation.ini";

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

/// `Custom/AllowedPlayerRaces.ini` — which races may be created. All seven are
/// `True` on this dist, so the gate is a no-op today; it is ported because an
/// operator flipping one off is exactly the "explicitly enables" case, and a
/// missing gate would silently ignore them.
#[derive(Debug, Clone)]
pub struct AllowedRacesConfig {
    /// Indexed by Java's `Race` ordinal: 0 human, 1 elf, 2 dark elf, 3 orc,
    /// 4 dwarf, 5 kamael, 6 ertheia. Java's own defaults are all `true`.
    allowed: [bool; 7],
}

impl Default for AllowedRacesConfig {
    fn default() -> Self {
        Self { allowed: [true; 7] }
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

    /// Test seam: build a config with an explicit allow-list.
    pub fn with_allowed_for_test(allowed: [bool; 7]) -> Self {
        Self { allowed }
    }

    /// Whether `race` (a Java `Race` ordinal) may be created. An unknown
    /// ordinal is allowed — Java's `switch` has no `default` arm that refuses,
    /// so a race it does not name falls through to creation.
    pub fn allows(&self, race: i32) -> bool {
        usize::try_from(race)
            .ok()
            .and_then(|i| self.allowed.get(i).copied())
            .unwrap_or(true)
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
}

impl Default for BankingConfig {
    fn default() -> Self {
        // Java `Config`'s defaults for an absent file.
        Self {
            enabled: false,
            goldbars: 1,
            adena: 500_000_000,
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
        }
    }
}

/// A comma-separated id list; blank entries are skipped, as Java's
/// `if (!id.isEmpty()) add(Integer.parseInt(id.trim()))` does.
fn ids(p: &PropertiesParser, key: &str) -> rustc_hash::FxHashSet<i32> {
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
    pub excluded_from_spawn: rustc_hash::FxHashSet<i32>,
    pub excluded_from_defeat: rustc_hash::FxHashSet<i32>,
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
/// `Custom/WalkerBotProtection.ini` — one key each.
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
    /// `SayuneForAll.ini`'s `FreeJumpsForAll` — Sayune for every class, not
    /// only the Awakened (`SIXTH_CLASS_GROUP`). False on this dist.
    pub free_jumps_for_all: bool,
    /// `FakePlayers.ini`'s `EnableFakePlayers` (`FakePlayersConfig.
    /// FAKE_PLAYERS_ENABLED`) — whether `NpcData` keeps the `<fakePlayer>`
    /// templates (and so `FakePlayerData` learns their names). False on this
    /// dist.
    pub fake_players_enabled: bool,
    /// `FakePlayers.ini`'s `FakePlayerChat` (`FAKE_PLAYER_CHAT`): a whisper
    /// to a talkable fake player is echoed and answered from
    /// `FakePlayerChatData.xml`; off, it is refused as message refusal. True
    /// on this dist (behind `EnableFakePlayers`).
    pub fake_player_chat: bool,
    /// `FakePlayerUseShots` (`FAKE_PLAYER_USE_SHOTS`): a fake player charges
    /// soulshots / spiritshots on every attack and cast (`Npc.rechargeShots`).
    pub fake_player_use_shots: bool,
    /// `FakePlayerKillsRewardPvP` (`FAKE_PLAYER_KILL_PVP`): killing a flagged
    /// fake player counts a PvP kill (`Npc.doDie`).
    pub fake_player_kill_pvp: bool,
    /// `FakePlayerUnflaggedKillsKarma` (`FAKE_PLAYER_KILL_KARMA`): killing an
    /// unflagged fake player costs karma and counts a PK (`Npc.doDie`), and a
    /// fake player killing an unflagged player loses 150 reputation
    /// (`Player.doDie`).
    pub fake_player_kill_karma: bool,
    /// `FakePlayerAutoAttackable` (`FAKE_PLAYER_AUTO_ATTACKABLE`): a fake
    /// player can be attacked without a PvP flag, and attacking one flags no
    /// one.
    pub fake_player_auto_attackable: bool,
    /// `FakePlayerAggroMonsters` / `FakePlayerAggroPlayers` /
    /// `FakePlayerAggroFPC`: what an aggressive fake player picks a fight
    /// with (`AttackableAI.thinkActive`); the last also lets fake players hurt
    /// and hate each other.
    pub fake_player_aggro_monsters: bool,
    pub fake_player_aggro_players: bool,
    pub fake_player_aggro_fpc: bool,
    /// `FakePlayerCanDropItems` (`FAKE_PLAYER_CAN_DROP_ITEMS`): a monster a
    /// fake player kills drops its loot (`Attackable.doItemDrop`).
    pub fake_player_can_drop_items: bool,
    /// `FakePlayerCanPickup` (`FAKE_PLAYER_CAN_PICKUP`): the fake player then
    /// walks over and picks that loot up (`AttackableAI.thinkActive`).
    pub fake_player_can_pickup: bool,
    /// `PasswordChange.ini`'s `AllowChangePassword` — `MasterHandler`
    /// registers the `.changepassword` voiced command. False on this dist.
    pub allow_change_password: bool,
    /// `PvpAnnounce.ini`'s `AnnouncePkPvP` (`PvpAnnounceConfig.ANNOUNCE_PK_PVP`):
    /// a PK or PvP kill (of a player, or of a fake player) is told to everyone
    /// online. False on this dist.
    pub announce_pk_pvp: bool,
    /// `AnnouncePkPvPNormalMessage` (True): as the `$s1` system message (1987);
    /// off, as an announcement-channel line.
    pub announce_pk_pvp_normal_message: bool,
    /// `AnnouncePkMsg` / `AnnouncePvpMsg`: the lines, with `$killer` and
    /// `$target` replaced by the two names.
    pub announce_pk_msg: String,
    pub announce_pvp_msg: String,
    /// `FactionSystem.ini`'s `EnableFactionSystem`
    /// (`FactionSystemConfig.FACTION_SYSTEM_ENABLED`): the Good-vs-Evil
    /// custom (`game_loop::character::good_evil`). False on this dist.
    pub faction_system_enabled: bool,
    /// `StartingLocation` (85332,16199,-1252): where every new character
    /// starts while the system is on.
    pub faction_starting_location: (i32, i32, i32),
    /// `ManagerSpawnLocation` (85712,15974,-1260,26808): the faction
    /// manager's (npc 500) spawn, x, y, z, heading.
    pub faction_manager_location: (i32, i32, i32, i32),
    /// `GoodBaseLocation` / `EvilBaseLocation`: where choosing a side sends a
    /// player, and where they respawn (`RespawnAtFactionBase`).
    pub faction_good_base_location: (i32, i32, i32),
    pub faction_evil_base_location: (i32, i32, i32),
    /// `EnableFactionGuards` (True): a guard whose template carries the other
    /// side's team name as a clan is open to, and attacks, a faction player.
    pub faction_guards_enabled: bool,
    /// `GoodTeamName` / `EvilTeamName` ("Good" / "Evil"): the team names, which
    /// a faction guard's `<clanList>` names.
    pub faction_good_team_name: String,
    pub faction_evil_team_name: String,
    /// `GoodNameColor` / `EvilNameColor` (`00FF00` / `0000FF`, BBGGRR): the
    /// name and title colour of each side.
    pub faction_good_name_color: i32,
    pub faction_evil_name_color: i32,
    /// `RespawnAtFactionBase` (True): a dead or escaping player goes to their
    /// side's base, not the nearest town.
    pub faction_respawn_at_base: bool,
    /// `FactionAutoNobless` (False): choosing a side makes the player noble.
    pub faction_auto_nobless: bool,
    /// `EnableFactionChat` (True): the chat channels keep the sides apart.
    pub faction_specific_chat: bool,
    /// `BalanceOnlinePlayers` (True) / `BalancePlayerExceedLimit` (20): a
    /// side with that many more players online than the other takes no one.
    pub faction_balance_online_players: bool,
    pub faction_balance_player_exceed_limit: i32,
    /// `StartingLocation.ini`'s `CustomStartingLocation`
    /// (`StartingLocationConfig.CUSTOM_STARTING_LOC`): every new character
    /// starts at `CustomStartingLocX/Y/Z`, ahead of the faction system's
    /// point. False on this dist.
    pub custom_starting_location_enabled: bool,
    /// `CustomStartingLocX/Y/Z` (50821, 186527, -3625, Giran Harbor).
    pub custom_starting_location: (i32, i32, i32),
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
            faction_evil_base_location: (-44037, -113283, -237),
            faction_guards_enabled: true,
            faction_good_team_name: "Good".into(),
            faction_evil_team_name: "Evil".into(),
            faction_good_name_color: 0x00FF00,
            faction_evil_name_color: 0x0000FF,
            faction_respawn_at_base: true,
            faction_auto_nobless: false,
            faction_specific_chat: true,
            faction_balance_online_players: true,
            faction_balance_player_exceed_limit: 20,
            custom_starting_location_enabled: false,
            custom_starting_location: (50821, 186527, -3625),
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
            buffer_max_schemes: buffer
                .get_int("BufferMaxSchemesPerChar", d.buffer_max_schemes as i32)
                .max(0) as usize,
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

/// `FactionSystemConfig`'s `"x,y,z[,heading]"` split. A missing or unparsable
/// value keeps the default (Java would throw at load); a missing heading is 0.
fn location(raw: &str, d: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let parts: Vec<Option<i32>> = raw.split(',').map(|v| v.trim().parse().ok()).collect();
    match parts.as_slice() {
        [Some(x), Some(y), Some(z)] => (*x, *y, *z, 0),
        [Some(x), Some(y), Some(z), Some(h), ..] => (*x, *y, *z, *h),
        _ => d,
    }
}

fn xyz((x, y, z, _): (i32, i32, i32, i32)) -> (i32, i32, i32) {
    (x, y, z)
}

fn no_heading((x, y, z): (i32, i32, i32)) -> (i32, i32, i32, i32) {
    (x, y, z, 0)
}

/// `Integer.decode("0x" + value)` on a `BBGGRR` string; unparsable keeps the
/// default.
fn hex_color(raw: &str, default: i32) -> i32 {
    i32::from_str_radix(raw.trim(), 16).unwrap_or(default)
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
        assert!(!misc.fake_players_enabled, "EnableFakePlayers = False");
        assert!(misc.fake_player_chat, "FakePlayerChat = True");
        assert!(misc.fake_player_use_shots && misc.fake_player_kill_pvp);
        assert!(misc.fake_player_kill_karma && !misc.fake_player_auto_attackable);
        assert!(misc.fake_player_aggro_monsters && !misc.fake_player_aggro_players);
        assert!(!misc.fake_player_aggro_fpc);
        assert!(misc.fake_player_can_drop_items && misc.fake_player_can_pickup);
        assert!(!misc.allow_change_password, "AllowChangePassword = False");
        assert!(!misc.announce_pk_pvp && misc.announce_pk_pvp_normal_message);
        assert_eq!(misc.announce_pk_msg, "$killer has slaughtered $target");
        assert_eq!(misc.announce_pvp_msg, "$killer has defeated $target");
        assert!(!misc.faction_system_enabled, "EnableFactionSystem = False");
        assert!(misc.faction_guards_enabled, "EnableFactionGuards = True");
        assert_eq!(misc.faction_good_team_name, "Good");
        assert_eq!(misc.faction_evil_team_name, "Evil");
        assert_eq!(misc.faction_starting_location, (85332, 16199, -1252));
        assert_eq!(misc.faction_manager_location, (85712, 15974, -1260, 26808));
        assert_eq!(misc.faction_good_base_location, (45306, 48878, -3058));
        assert_eq!(misc.faction_evil_base_location, (-44037, -113283, -237));
        assert_eq!(misc.faction_good_name_color, 0x00FF00);
        assert_eq!(misc.faction_evil_name_color, 0x0000FF);
        assert!(misc.faction_respawn_at_base && !misc.faction_auto_nobless);
        assert!(misc.faction_specific_chat && misc.faction_balance_online_players);
        assert_eq!(misc.faction_balance_player_exceed_limit, 20);
        assert!(
            !misc.custom_starting_location_enabled,
            "CustomStartingLocation = False"
        );
        assert_eq!(misc.custom_starting_location, (50821, 186527, -3625));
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
            (0..5).all(|r| races.allows(r)),
            "every race is allowed on this dist"
        );
    }

    /// An unknown race ordinal falls through to allowed — Java's `switch` has
    /// no refusing `default` arm.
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
