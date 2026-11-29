//! `Custom/PvpRewardItem.ini`, `Custom/PvpTitleColor.ini`,
//! `Custom/RandomSpawns.ini`, `Custom/ChatModeration.ini` and
//! `Custom/NoblessMaster.ini` — the moderate tier of the G33 `Custom/*.ini`
//! audit (`PLAN_G33_CUSTOM_INI_AUDIT.md`). All five are enabled on this
//! dist and live in Java.

use std::collections::HashSet;

use commons::config::PropertiesParser;

pub const PVP_REWARD_ITEM_CONFIG_FILE: &str = "config/Custom/PvpRewardItem.ini";
pub const PVP_ANNOUNCE_CONFIG_FILE: &str = "config/Custom/PvpAnnounce.ini";
pub const PVP_TITLE_COLOR_CONFIG_FILE: &str = "config/Custom/PvpTitleColor.ini";
pub const RANDOM_SPAWNS_CONFIG_FILE: &str = "config/Custom/RandomSpawns.ini";
pub const CHAT_MODERATION_CONFIG_FILE: &str = "config/Custom/ChatModeration.ini";
pub const NOBLESS_MASTER_CONFIG_FILE: &str = "config/Custom/NoblessMaster.ini";
pub const DELEVEL_MANAGER_CONFIG_FILE: &str = "config/Custom/DelevelManager.ini";
pub const FACTION_SYSTEM_CONFIG_FILE: &str = "config/Custom/FactionSystem.ini";

/// `Custom/PvpRewardItem.ini` — an item paid to the killer on a PvP or PK kill.
/// **300 000 adena per PvP kill** on this dist; the PK arm ships off.
#[derive(Debug, Clone)]
pub struct PvpRewardConfig {
    /// `RewardPvpItem` (True here) — pay out when the victim was **flagged**.
    pub reward_pvp: bool,
    pub pvp_item_id: i32,
    pub pvp_item_amount: i64,
    /// `RewardPvpItemMessage` — send the "you obtained" line with it.
    pub pvp_message: bool,
    /// `RewardPkItem` (False here) — pay out when the victim was *not* flagged,
    /// i.e. the killer is a PK.
    pub reward_pk: bool,
    pub pk_item_id: i32,
    pub pk_item_amount: i64,
    pub pk_message: bool,
    /// `DisableRewardsInInstances` / `DisableRewardsInPvpZones` (both True) —
    /// one shared guard covering *both* rewards, checked before either.
    pub disable_in_instances: bool,
    pub disable_in_pvp_zones: bool,
}

impl Default for PvpRewardConfig {
    fn default() -> Self {
        // Java `Config`'s defaults for an absent file.
        Self {
            reward_pvp: false,
            pvp_item_id: 57,
            pvp_item_amount: 1000,
            pvp_message: false,
            reward_pk: false,
            pk_item_id: 57,
            pk_item_amount: 500,
            pk_message: false,
            disable_in_instances: false,
            disable_in_pvp_zones: false,
        }
    }
}

impl PvpRewardConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            PVP_REWARD_ITEM_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            reward_pvp: p.get_bool("RewardPvpItem", d.reward_pvp),
            pvp_item_id: p.get_int("RewardPvpItemId", d.pvp_item_id),
            pvp_item_amount: p.get_long("RewardPvpItemAmount", d.pvp_item_amount),
            pvp_message: p.get_bool("RewardPvpItemMessage", d.pvp_message),
            reward_pk: p.get_bool("RewardPkItem", d.reward_pk),
            pk_item_id: p.get_int("RewardPkItemId", d.pk_item_id),
            pk_item_amount: p.get_long("RewardPkItemAmount", d.pk_item_amount),
            pk_message: p.get_bool("RewardPkItemMessage", d.pk_message),
            disable_in_instances: p.get_bool("DisableRewardsInInstances", d.disable_in_instances),
            disable_in_pvp_zones: p.get_bool("DisableRewardsInPvpZones", d.disable_in_pvp_zones),
        }
    }
}

/// One rung of the PvP title ladder: at `kills` or more (and below the next
/// rung's), wear `title` in `color`.
#[derive(Debug, Clone)]
pub struct PvpRank {
    pub kills: i32,
    /// Java stores the colour as an int decoded from a **BBGGRR** hex string —
    /// the client's byte order, not RGB.
    pub color: i32,
    pub title: String,
}

/// `Custom/PvpAnnounce.ini` — a world announcement on a PvP or PK kill (off
/// on this dist).
#[derive(Debug, Clone)]
pub struct PvpAnnounceConfig {
    /// `AnnouncePkPvP`.
    pub enabled: bool,
    /// `AnnouncePkPvPNormalMessage`: the `S1_3` system message; off, a yellow
    /// announcement.
    pub normal_message: bool,
    /// `AnnouncePkMsg`, with `$killer` and `$target`.
    pub pk_msg: String,
    /// `AnnouncePvpMsg`.
    pub pvp_msg: String,
}

impl Default for PvpAnnounceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            normal_message: true,
            pk_msg: "$killer has slaughtered $target".to_string(),
            pvp_msg: "$killer has defeated $target".to_string(),
        }
    }
}

impl PvpAnnounceConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, PVP_ANNOUNCE_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("AnnouncePkPvP", d.enabled),
            normal_message: p.get_bool("AnnouncePkPvPNormalMessage", d.normal_message),
            pk_msg: p.get_string("AnnouncePkMsg", &d.pk_msg),
            pvp_msg: p.get_string("AnnouncePvpMsg", &d.pvp_msg),
        }
    }
}

/// `Custom/PvpTitleColor.ini` — a five-rung ladder that renames and recolours a
/// player's title as their PvP count climbs.
#[derive(Debug, Clone, Default)]
pub struct PvpTitleColorConfig {
    /// `EnablePvPColorSystem` (True here).
    pub enabled: bool,
    /// The five rungs, ascending. Java hard-codes exactly five.
    pub ranks: Vec<PvpRank>,
}

impl PvpTitleColorConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            PVP_TITLE_COLOR_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let ranks = (1..=5)
            .map(|i| PvpRank {
                kills: p.get_int(&format!("PvpAmount{i}"), i32::MAX),
                color: parse_hex_color(&p.get_string(&format!("ColorForAmount{i}"), "")),
                title: p.get_string(&format!("PvPTitleForAmount{i}"), ""),
            })
            .collect();
        Self {
            enabled: p.get_bool("EnablePvPColorSystem", false),
            ranks,
        }
    }

    /// The rung `pvp_kills` earns, or `None` below the first. Java's chain of
    /// `>= amountN && < amountN+1` tests, with the last one open-ended.
    pub fn rank_for(&self, pvp_kills: i32) -> Option<&PvpRank> {
        if !self.enabled {
            return None;
        }
        self.ranks
            .iter()
            .rev()
            .find(|r| pvp_kills >= r.kills && r.kills != i32::MAX)
    }
}

/// Java `Integer.decode("0x" + value)` on a `BBGGRR` string.
fn parse_hex_color(raw: &str) -> i32 {
    i32::from_str_radix(raw.trim(), 16).unwrap_or(0)
}

/// `Custom/RandomSpawns.ini` — jitter a monster's spawn point so a camp is not
/// pinned to the same coordinates every respawn.
#[derive(Debug, Clone, Default)]
pub struct RandomSpawnsConfig {
    /// `EnableRandomMonsterSpawns` (True here).
    pub enabled: bool,
    /// `MaxSpawnMobRange` (100). Java's minimum is its negative, so the offset
    /// is symmetric about the spawn point.
    pub max_range: i32,
    /// `MobsSpawnNotRandom` — ids that keep their exact coordinates (raid
    /// minions, quest chests, the Four Sepulchers' furniture …).
    pub never_random: HashSet<i32>,
}

impl RandomSpawnsConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, RANDOM_SPAWNS_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            enabled: p.get_bool("EnableRandomMonsterSpawns", false),
            max_range: p.get_int("MaxSpawnMobRange", 150),
            never_random: p
                .get_string("MobsSpawnNotRandom", "")
                .split(',')
                .filter_map(|id| id.trim().parse().ok())
                .collect(),
        }
    }
}

/// `Custom/ChatModeration.ini` + `Custom/NoblessMaster.ini` +
/// `Custom/DelevelManager.ini`.
#[derive(Debug, Clone)]
pub struct CustomNpcConfig {
    /// `ChatAdmin` (True here) — the `.banchat`/`.unbanchat` voiced commands,
    /// gated on the same access table as the `//` form.
    pub chat_admin: bool,
    /// `Enabled` — the Noblesse Master NPC grants nobless for a level.
    ///
    /// **Reachable only if spawned.** The npc template (1003000, "Kadmos")
    /// ships in `stats/npcs/custom/`, but *no spawn file places it* — so on an
    /// untouched dist the only way to meet him is `//spawn 1003000`. Java is in
    /// exactly the same position; the feature is ported so that a GM spawn or
    /// an operator's own spawn file behaves the same in both.
    pub nobless_master_enabled: bool,
    pub nobless_master_npc_id: i32,
    pub nobless_master_level: i32,
    /// `ItemId` (57) / `ItemCount` (0 = free) — the fee, checked and taken
    /// before the tiara and the nobless.
    pub nobless_master_item_id: i32,
    pub nobless_master_item_count: i64,
    /// `RewardTiara` — also hand over the Noblesse Tiara (7694).
    pub nobless_master_tiara: bool,
    /// `Enabled` — the Delevel Manager NPC takes a level for items (False
    /// here). Like the Noblesse Master, its template (1002000 "Jeadin")
    /// ships but nothing spawns it.
    pub delevel_manager_enabled: bool,
    pub delevel_manager_npc_id: i32,
    /// `RequiredItemId` / `RequiredItemCount` — the fee per level.
    pub delevel_manager_item_id: i32,
    pub delevel_manager_item_count: i64,
    /// `MimimumDelevel` (Java's spelling) — the level it will not go under.
    pub delevel_manager_minimum: i32,
}

impl Default for CustomNpcConfig {
    fn default() -> Self {
        Self {
            chat_admin: false,
            nobless_master_enabled: false,
            nobless_master_npc_id: 1003000,
            nobless_master_level: 80,
            nobless_master_item_id: 57,
            nobless_master_item_count: 0,
            nobless_master_tiara: false,
            delevel_manager_enabled: false,
            delevel_manager_npc_id: 1002000,
            delevel_manager_item_id: 4356,
            delevel_manager_item_count: 2,
            delevel_manager_minimum: 20,
        }
    }
}

impl CustomNpcConfig {
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let chat = PropertiesParser::load_rel(root, CHAT_MODERATION_CONFIG_FILE);
        let nobless = PropertiesParser::load_rel(root, NOBLESS_MASTER_CONFIG_FILE);
        let delevel = PropertiesParser::load_rel(root, DELEVEL_MANAGER_CONFIG_FILE);
        Self {
            chat_admin: chat.get_bool("ChatAdmin", d.chat_admin),
            nobless_master_enabled: nobless.get_bool("Enabled", d.nobless_master_enabled),
            nobless_master_npc_id: nobless.get_int("NpcId", d.nobless_master_npc_id),
            nobless_master_level: nobless.get_int("LevelRequirement", d.nobless_master_level),
            nobless_master_item_id: nobless.get_int("ItemId", d.nobless_master_item_id),
            nobless_master_item_count: nobless.get_long("ItemCount", d.nobless_master_item_count),
            nobless_master_tiara: nobless.get_bool("RewardTiara", d.nobless_master_tiara),
            delevel_manager_enabled: delevel.get_bool("Enabled", d.delevel_manager_enabled),
            delevel_manager_npc_id: delevel.get_int("NpcId", d.delevel_manager_npc_id),
            delevel_manager_item_id: delevel.get_int("RequiredItemId", d.delevel_manager_item_id),
            delevel_manager_item_count: delevel
                .get_long("RequiredItemCount", d.delevel_manager_item_count),
            delevel_manager_minimum: delevel.get_int("MimimumDelevel", d.delevel_manager_minimum),
        }
    }
}

/// `Custom/FactionSystem.ini` — Good against Evil: the faction manager, the
/// faction guards, the faction bases and chat (off on this dist).
#[derive(Debug, Clone)]
pub struct FactionSystemConfig {
    /// `EnableFactionSystem`.
    pub enabled: bool,
    /// `StartingLocation` — where a new character is created.
    pub starting_location: (i32, i32, i32),
    /// `ManagerSpawnLocation` — x, y, z, heading of the Faction Manager (500).
    pub manager_location: (i32, i32, i32, i32),
    /// `GoodBaseLocation` / `EvilBaseLocation` — each side's respawn point.
    pub good_base_location: (i32, i32, i32),
    pub evil_base_location: (i32, i32, i32),
    /// `GoodTeamName` / `EvilTeamName` — also the guards' `clanList` names.
    pub good_team_name: String,
    pub evil_team_name: String,
    /// `GoodNameColor` / `EvilNameColor`, read as Java's
    /// `Integer.decode("0x" + value)`.
    pub good_name_color: i32,
    pub evil_name_color: i32,
    /// `EnableFactionGuards` — guards of the other side's clan fight.
    pub guards_enabled: bool,
    /// `RespawnAtFactionBase`.
    pub respawn_at_base: bool,
    /// `FactionAutoNobless` — choosing a side makes the player noble.
    pub auto_nobless: bool,
    /// `EnableFactionChat` — the chat channels keep to a side.
    pub specific_chat: bool,
    /// `BalanceOnlinePlayers` / `BalancePlayerExceedLimit`.
    pub balance_online_players: bool,
    pub balance_player_exceed_limit: i32,
}

impl Default for FactionSystemConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            starting_location: (85332, 16199, -1252),
            manager_location: (85712, 15974, -1260, 26808),
            good_base_location: (45306, 48878, -3058),
            evil_base_location: (-44037, -113283, -237),
            good_team_name: "Good".to_string(),
            evil_team_name: "Evil".to_string(),
            good_name_color: 0x00FF00,
            evil_name_color: 0x0000FF,
            guards_enabled: true,
            respawn_at_base: true,
            auto_nobless: false,
            specific_chat: true,
            balance_online_players: true,
            balance_player_exceed_limit: 20,
        }
    }
}

/// A comma-separated coordinate list, the default's values where one is
/// missing or not a number.
fn coords<const N: usize>(p: &PropertiesParser, key: &str, default: [i32; N]) -> [i32; N] {
    let raw = p.get_string(key, "");
    let mut out = default;
    for (slot, v) in out.iter_mut().zip(raw.split(',')) {
        if let Ok(v) = v.trim().parse() {
            *slot = v;
        }
    }
    out
}

/// Java `Integer.decode("0x" + value)`, the default when it isn't hex.
fn hex_color(p: &PropertiesParser, key: &str, default: i32) -> i32 {
    i32::from_str_radix(p.get_string(key, "").trim(), 16).unwrap_or(default)
}

impl FactionSystemConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, FACTION_SYSTEM_CONFIG_FILE);
        let d = Self::default();
        let tri = |t: (i32, i32, i32)| [t.0, t.1, t.2];
        let [sx, sy, sz] = coords(&p, "StartingLocation", tri(d.starting_location));
        let m = d.manager_location;
        let [mx, my, mz, mh] = coords(&p, "ManagerSpawnLocation", [m.0, m.1, m.2, m.3]);
        let [gx, gy, gz] = coords(&p, "GoodBaseLocation", tri(d.good_base_location));
        let [ex, ey, ez] = coords(&p, "EvilBaseLocation", tri(d.evil_base_location));
        Self {
            enabled: p.get_bool("EnableFactionSystem", d.enabled),
            starting_location: (sx, sy, sz),
            manager_location: (mx, my, mz, mh),
            good_base_location: (gx, gy, gz),
            evil_base_location: (ex, ey, ez),
            good_team_name: p.get_string("GoodTeamName", &d.good_team_name),
            evil_team_name: p.get_string("EvilTeamName", &d.evil_team_name),
            good_name_color: hex_color(&p, "GoodNameColor", d.good_name_color),
            evil_name_color: hex_color(&p, "EvilNameColor", d.evil_name_color),
            guards_enabled: p.get_bool("EnableFactionGuards", d.guards_enabled),
            respawn_at_base: p.get_bool("RespawnAtFactionBase", d.respawn_at_base),
            auto_nobless: p.get_bool("FactionAutoNobless", d.auto_nobless),
            specific_chat: p.get_bool("EnableFactionChat", d.specific_chat),
            balance_online_players: p.get_bool("BalanceOnlinePlayers", d.balance_online_players),
            balance_player_exceed_limit: p
                .get_int("BalancePlayerExceedLimit", d.balance_player_exceed_limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIST: &str = crate::data::DIST_GAME;

    #[test]
    fn dist_values_load() {
        let pvp = PvpRewardConfig::load_from(DIST);
        assert!(!pvp.reward_pvp, "RewardPvpItem = False");
        assert_eq!((pvp.pvp_item_id, pvp.pvp_item_amount), (57, 1000));
        assert!(!pvp.reward_pk, "the PK arm ships off");
        assert!(pvp.disable_in_instances && pvp.disable_in_pvp_zones);

        let npc = CustomNpcConfig::load_from(DIST);
        assert!(npc.chat_admin && !npc.nobless_master_enabled);
        assert_eq!(npc.nobless_master_level, 80);
        assert!(!npc.delevel_manager_enabled);

        let faction = FactionSystemConfig::load_from(DIST);
        assert!(!faction.enabled);
        assert_eq!(faction.manager_location, (85712, 15974, -1260, 26808));
        assert_eq!(faction.evil_base_location, (-44037, -113283, -237));
        assert_eq!(
            (faction.good_name_color, faction.evil_name_color),
            (0x00FF00, 0x0000FF)
        );
        assert_eq!(faction.balance_player_exceed_limit, 20);
        assert_eq!(
            (
                npc.delevel_manager_npc_id,
                npc.delevel_manager_item_id,
                npc.delevel_manager_item_count,
                npc.delevel_manager_minimum
            ),
            (1002000, 4356, 2, 20)
        );

        let spawns = RandomSpawnsConfig::load_from(DIST);
        assert!(spawns.enabled);
        assert_eq!(spawns.max_range, 150);
        // The multi-line `\`-continued list parses whole.
        assert_eq!(spawns.never_random.len(), 95, "every id on the list");
        assert!(spawns.never_random.contains(&18812));
        assert!(spawns.never_random.contains(&23235), "the last one too");
    }

    /// The ladder: below the first rung nothing applies; each threshold is
    /// inclusive; the top rung is open-ended.
    #[test]
    fn the_pvp_ladder_picks_the_right_rung() {
        // The shipped ladder, switched on (it ships off).
        let mut cfg = PvpTitleColorConfig::load_from(DIST);
        assert!(!cfg.enabled, "EnablePvPColorSystem = False");
        cfg.enabled = true;
        assert!(cfg.rank_for(499).is_none(), "below the first rung");
        assert_eq!(cfg.rank_for(500).unwrap().title, "Sergeant");
        assert_eq!(cfg.rank_for(999).unwrap().title, "Sergeant");
        assert_eq!(cfg.rank_for(1000).unwrap().title, "Lieutenant");
        assert_eq!(cfg.rank_for(4999).unwrap().title, "Major");
        assert_eq!(cfg.rank_for(1_000_000).unwrap().title, "General");
        // `9C9C9C` is read as the client's BBGGRR int, not as RGB.
        assert_eq!(cfg.rank_for(500).unwrap().color, 0x9C_9C_9C);
    }

    /// Disabled → no rung at any count, so nothing overwrites a player's title.
    #[test]
    fn a_disabled_ladder_never_applies() {
        let mut cfg = PvpTitleColorConfig::load_from(DIST);
        cfg.enabled = false;
        assert!(cfg.rank_for(1_000_000).is_none());
    }
}
