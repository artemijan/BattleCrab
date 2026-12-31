//! `Custom/PvpRewardItem.ini`, `Custom/PvpTitleColor.ini`,
//! `Custom/RandomSpawns.ini`, `Custom/ChatModeration.ini` and
//! `Custom/NoblessMaster.ini` — the moderate tier of the G33 `Custom/*.ini`
//! audit (`PLAN_G33_CUSTOM_INI_AUDIT.md`). All five are enabled on this
//! dist and live in Java.

use rustc_hash::FxHashSet;

use commons::config::{IniSection, PropertiesParser};
use commons::ini_settings;

/// `Custom/PvpRewardItem.ini` — an item paid to the killer on a `PvP` or PK kill.
/// **300 000 adena per `PvP` kill** on this dist; the PK arm ships off.
#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of PvpRewardItem.ini"
)]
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

// Java `Config`'s defaults for an absent file.
ini_settings!(PvpRewardConfig, "config/Custom/PvpRewardItem.ini", {
    reward_pvp: get_bool("RewardPvpItem", false),
    pvp_item_id: get_int("RewardPvpItemId", 57),
    pvp_item_amount: get_long("RewardPvpItemAmount", 1000),
    pvp_message: get_bool("RewardPvpItemMessage", false),
    reward_pk: get_bool("RewardPkItem", false),
    pk_item_id: get_int("RewardPkItemId", 57),
    pk_item_amount: get_long("RewardPkItemAmount", 500),
    pk_message: get_bool("RewardPkItemMessage", false),
    disable_in_instances: get_bool("DisableRewardsInInstances", false),
    disable_in_pvp_zones: get_bool("DisableRewardsInPvpZones", false),
});

/// One rung of the `PvP` title ladder: at `kills` or more (and below the next
/// rung's), wear `title` in `color`.
#[derive(Debug, Clone)]
pub struct PvpRank {
    pub kills: i32,
    /// Java stores the colour as an int decoded from a **BBGGRR** hex string —
    /// the client's byte order, not RGB.
    pub color: i32,
    pub title: String,
}

/// `Custom/PvpTitleColor.ini` — a five-rung ladder that renames and recolours a
/// player's title as their `PvP` count climbs.
#[derive(Debug, Clone, Default)]
pub struct PvpTitleColorConfig {
    /// `EnablePvPColorSystem` (True here).
    pub enabled: bool,
    /// The five rungs, ascending. Java hard-codes exactly five.
    pub ranks: Vec<PvpRank>,
}

impl PvpTitleColorConfig {
    /// The rung `pvp_kills` earns, or `None` below the first. Java's chain of
    /// `>= amountN && < amountN+1` tests, with the last one open-ended.
    #[must_use]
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

impl IniSection for PvpTitleColorConfig {
    const FILE: &'static str = "config/Custom/PvpTitleColor.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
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
    pub never_random: FxHashSet<i32>,
}

impl IniSection for RandomSpawnsConfig {
    const FILE: &'static str = "config/Custom/RandomSpawns.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            enabled: p.get_bool("EnableRandomMonsterSpawns", false),
            max_range: p.get_int("MaxSpawnMobRange", 150),
            never_random: p.get_list("MobsSpawnNotRandom", "", ','),
        }
    }
}

/// `Custom/ChatModeration.ini`.
#[derive(Debug, Clone)]
pub struct ChatModerationConfig {
    /// `ChatAdmin` (True here) — the `.banchat`/`.unbanchat` voiced commands,
    /// gated on the same access table as the `//` form.
    pub chat_admin: bool,
}

ini_settings!(ChatModerationConfig, "config/Custom/ChatModeration.ini", {
    chat_admin: get_bool("ChatAdmin", false),
});

/// `Custom/NoblessMaster.ini`: the Noblesse Master NPC grants nobless for a
/// level.
///
/// **Reachable only if spawned.** The npc template (1003000, "Kadmos")
/// ships in `stats/npcs/custom/`, but *no spawn file places it* — so on an
/// untouched dist the only way to meet him is `//spawn 1003000`. Java is in
/// exactly the same position; the feature is ported so that a GM spawn or
/// an operator's own spawn file behaves the same in both.
#[derive(Debug, Clone)]
pub struct NoblessMasterConfig {
    pub enabled: bool,
    pub npc_id: i32,
    pub level: i32,
    /// `ItemId` / `ItemCount` — the price; a count of 0 asks for nothing.
    pub item_id: i32,
    pub item_count: i64,
    /// `RewardTiara` — also hand over the Noblesse Tiara (7694).
    pub tiara: bool,
    /// `LevelRewarded` — the noble level granted: 1 noble, 2 exalted.
    pub level_rewarded: i32,
}

ini_settings!(NoblessMasterConfig, "config/Custom/NoblessMaster.ini", {
    enabled: get_bool("Enabled", false),
    npc_id: get_int("NpcId", 1_003_000),
    level: get_int("LevelRequirement", 80),
    item_id: get_int("ItemId", 57),
    item_count: get_long("ItemCount", 0),
    tiara: get_bool("RewardTiara", true),
    level_rewarded: get_int("LevelRewarded", 1),
});

#[cfg(test)]
mod tests {
    use super::*;

    /// Below the first rung nothing applies, each threshold is inclusive, and
    /// the top rung is open-ended. Rungs 4 and 5 are left out of the file and
    /// never apply. Switched off, no count earns a rung, so nothing overwrites
    /// a player's title.
    #[test]
    fn the_pvp_ladder_picks_the_right_rung() {
        let ladder = |enabled: &str| {
            PvpTitleColorConfig::from_parser(&PropertiesParser::from_content(
                "PvpTitleColor.ini",
                &format!(
                    "EnablePvPColorSystem = {enabled}\n\
                     PvpAmount1 = 10\nColorForAmount1 = 0000FF\nPvPTitleForAmount1 = Bronze\n\
                     PvpAmount2 = 20\nColorForAmount2 = 00FF00\nPvPTitleForAmount2 = Silver\n\
                     PvpAmount3 = 30\nColorForAmount3 = FF0000\nPvPTitleForAmount3 = Gold\n"
                ),
            ))
        };
        let (on, off) = (ladder("True"), ladder("False"));
        for (kills, expected) in [
            (9, None),
            // The colour is the client's BBGGRR int, taken as written.
            (10, Some(("Bronze", 0x00_00_FF))),
            (19, Some(("Bronze", 0x00_00_FF))),
            (20, Some(("Silver", 0x00_FF_00))),
            (30, Some(("Gold", 0xFF_00_00))),
            (i32::MAX, Some(("Gold", 0xFF_00_00))),
        ] {
            let rank = on.rank_for(kills).map(|r| (r.title.as_str(), r.color));
            assert_eq!(rank, expected, "{kills} kills");
            assert!(off.rank_for(kills).is_none(), "{kills} kills, switched off");
        }
    }

    /// The shipped id list runs over many lines, each continued with `\`.
    #[test]
    fn the_never_random_list_reads_across_continued_lines() {
        let cfg = RandomSpawnsConfig::from_parser(&PropertiesParser::from_content(
            "RandomSpawns.ini",
            "MobsSpawnNotRandom = 100,\\\n  200, \\\n  300\nMaxSpawnMobRange = 40\n",
        ));
        assert_eq!(cfg.never_random, FxHashSet::from_iter([100, 200, 300]));
        assert_eq!(cfg.max_range, 40, "the key after the list is its own");
    }
}
