//! Per-player state with no system sweep of its own: the persisted variable
//! bag, client settings, UI layout, and the GM/admin flags.

use bevy_ecs::component::Component;
use std::collections::HashMap;

/// The per-character key/value store (Java `PlayerVariables`, table
/// `character_variables`). Java's `AbstractVariables` is a `StatSet` with typed
/// getters and a dirty flag that `storeMe` consults; here the map is plain and
/// the memory-first autosave flushes it wholesale with the rest of the
/// character, so no dirty tracking is needed.
///
/// The keys are the constants below, each beside the subsystem that reads
/// it; Java's others land with their subsystems. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerVariables(pub HashMap<String, String>);

/// Java `AccountVariables`: the account's `account_gsdata` rows, held by its
/// character in the world and written through on every change.
#[derive(Component, Debug, Clone, Default)]
pub struct AccountVariables(pub HashMap<String, String>);

/// Java `PremiumItem`: one `character_premium_items` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiumItem {
    pub item_id: i32,
    pub count: i64,
    pub sender: String,
}

/// Java `Player._premiumItems` (a `ConcurrentSkipListMap`, so by item number).
/// Rows reach the table from outside the server; it only spends them.
#[derive(Component, Debug, Clone, Default)]
pub struct PremiumItems(pub std::collections::BTreeMap<i32, PremiumItem>);

/// Java `Player._inCrystallize`: the crystallize estimate window is open
/// (`game_loop::items::crystallize`). Transient.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct InCrystallize;

/// `PlayerCollectionData`: one item registered into a collection slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectionEntry {
    pub collection_id: i32,
    pub item_id: i32,
    pub index: i32,
}

/// Java `Player._collections` and `_collectionFavorites`: the account's
/// tables `collections` and `collection_favorites`, held by its character in
/// the world. The entries keep the restore's index order, then registration
/// order.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerCollections {
    pub entries: Vec<CollectionEntry>,
    pub favorites: Vec<i32>,
}

/// Java `Player._relics` and `_relicCollections`, account-scoped like the
/// collections (`game_loop::character::relics`). The relics keep the
/// restore's id order, then acquisition order.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerRelics {
    pub relics: Vec<crate::db::RelicRow>,
    pub collections: Vec<crate::db::RelicCollectionRow>,
}

/// Java's `_adenLab*` fields: the Aden laboratory progress, by boss
/// (`game_loop::character::aden_lab`). Java's byte keys are `i32` here.
#[derive(Component, Debug, Clone, Default)]
pub struct AdenLab {
    /// The stored rows, until the enter-world restore applies them.
    pub loaded: Vec<crate::db::AdenLabRow>,
    /// `_adenLabCurrentlyUnlockedPage`: the page to play; 1 when absent.
    pub unlocked_page: std::collections::BTreeMap<i32, i32>,
    /// `_adenLabCurrentTranscendLevel`.
    pub transcend_level: std::collections::BTreeMap<i32, i32>,
    /// `_adenLabNormalGameOpenedCardsCount`: the current normal page's
    /// failed cards.
    pub opened_cards: std::collections::BTreeMap<i32, i32>,
    /// `_adenLabSpecialStagesDrawnOptions` and `…ConfirmedOptions`: boss →
    /// page → option → stage level.
    pub drawn: AdenLabOptions,
    pub confirmed: AdenLabOptions,
}

/// Java `PlayerRandomCraft` (`game_loop::character::random_craft`),
/// restored at load whatever `RandomCraftEnabled` says.
#[derive(Component, Debug, Clone, Default)]
pub struct RandomCraft {
    /// `_fullCraftPoints`: the refreshes in hand, at most 99.
    pub full_points: i32,
    /// `_craftPoints`: toward the next full point, 20,000,000 a point.
    pub points: i32,
    /// `_isSayhaRoll`: the next refresh gives two Sayha's Blessings.
    pub sayha_roll: bool,
    /// `_rewardList`: empty until the first refresh, or after a make; five
    /// slots once stored.
    pub rewards: Vec<RandomCraftSlot>,
    /// A make thrown on a short list leaves Java's `RandomCraftRequest`
    /// held, refusing the refresh, the make and the extraction until the
    /// next login. Not stored.
    pub request_held: bool,
}

/// Java `Player._vipTier` (`game_loop::character::vip`): set as the
/// character loads with `VipEnabled`, never stored (the points are an
/// account variable). Absent reads as tier 0.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Vip {
    pub tier: i32,
}

/// Java `CaptchaRequest` (`game_loop::character::captcha`): a captcha the
/// player must answer, never stored.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CaptchaRequest {
    pub captcha_id: i32,
    pub code: i32,
    /// `_count`: the wrong answers so far.
    pub count: i32,
    /// When the answer is due (epoch ms).
    pub timeout_at: i64,
    /// Ties the timeout task to this request.
    pub token: u64,
}

/// The attendance check's transient state (`game_loop::character::attendance`),
/// set at enter-world with `EnableAttendanceRewards`, never stored.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attendance {
    /// Java `_attendanceDelay`: when the day's reward may be taken (epoch
    /// ms); 0 for none.
    pub delay_until: i64,
    /// The tick of the enter-world that armed the reward-ready notice, so a
    /// notice from an earlier login of the character does not fire.
    pub login_tick: u64,
}

/// Java `HuntPass` (`game_loop::character::hunt_pass`): the account's Season
/// Pass as this character holds it. Always attached; only read with
/// `EnabledHuntPass`.
#[derive(Component, Debug, Clone, Default)]
pub struct HuntPass {
    pub points: i32,
    pub current_step: i32,
    pub reward_step: i32,
    pub premium: bool,
    pub premium_reward_step: i32,
    /// `_availableSayhaTime` and `_usedSayhaTime`, in seconds.
    pub sayha_available: i32,
    pub sayha_used: i32,
    /// `_rewardAlert`: a step reached and not claimed.
    pub reward_alert: bool,
    /// `_toggleSayha`: the sustention is on, so vitality does not move.
    pub sayha_on: bool,
    /// `_toggleStartTime`, epoch seconds; 0 when off.
    pub toggle_start: i32,
    /// `_sayhasSustentionTask != null`, and the seq that tells the running
    /// end task from a cancelled one.
    pub sayha_task: bool,
    pub sayha_seq: u64,
}

/// Java `AchievementBoxHolder` (`game_loop::character::achievement_box`),
/// restored at load with the box on.
#[derive(Component, Debug, Clone)]
pub struct AchievementBox {
    /// `_boxOwned`: the slots unlocked, 1 to 4.
    pub owned: i32,
    /// `_monsterPoints` and `_pvpPoints`.
    pub monster_points: i32,
    pub pvp_points: i32,
    /// `_pendingBoxSlotId`: the slot being opened, 0 for none.
    pub pending_slot: i32,
    /// `_boxTimeForOpen`: when it opens, epoch ms; 0 for none.
    pub open_time: i64,
    /// `_achievementBox`: `(state, type)` by slot. Four once stored; a slot
    /// unlocked inserts at its index.
    pub boxes: Vec<(AchievementBoxState, AchievementBoxType)>,
}

impl Default for AchievementBox {
    /// A character with no row: one slot, empty.
    fn default() -> Self {
        Self {
            owned: 1,
            monster_points: 0,
            pvp_points: 0,
            pending_slot: 0,
            open_time: 0,
            boxes: vec![(AchievementBoxState::Available, AchievementBoxType::Locked)],
        }
    }
}

/// Java `mechanics/prison/Prisoner` (`game_loop::character::prison`).
/// A default one is no prisoner: Java's `new Prisoner()`, with no donation
/// bail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Prisoner {
    pub char_id: i32,
    /// 1 or 2; 0 once released.
    pub zone_id: i32,
    /// `_sentenceTime` and `_timeSpent`, in ms. A prisoner is one whose
    /// sentence is not 0.
    pub sentence_time: i64,
    pub time_spent: i64,
    /// `_donationBailHolder`: `(item id, count)`, kept past the release.
    pub donation: Option<(i32, i64)>,
}

/// Java `Player._prisonerInfo`; the world's `prisoners` holds the same
/// prisoner while sentenced.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PrisonerInfo(pub Prisoner);

/// Java `Prisoner.sentenceTask`, armed while a prisoner stands in the prison.
#[derive(Component, Debug, Clone, Copy)]
pub struct PrisonSentenceTask {
    pub seq: u64,
}

/// `AchievementBoxStateType`, by ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AchievementBoxState {
    Locked,
    Available,
    Open,
    UnlockInProgress,
    ReceiveReward,
}

impl AchievementBoxState {
    pub fn from_ordinal(ordinal: i32) -> Option<Self> {
        Some(match ordinal {
            0 => Self::Locked,
            1 => Self::Available,
            2 => Self::Open,
            3 => Self::UnlockInProgress,
            4 => Self::ReceiveReward,
            _ => return None,
        })
    }
}

/// `AchievementBoxType`, by ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AchievementBoxType {
    Locked,
    Box2h,
    Box6h,
    Box12h,
}

impl AchievementBoxType {
    pub fn from_ordinal(ordinal: i32) -> Option<Self> {
        Some(match ordinal {
            0 => Self::Locked,
            1 => Self::Box2h,
            2 => Self::Box6h,
            3 => Self::Box12h,
            _ => return None,
        })
    }
}

/// `RandomCraftRewardItemHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomCraftSlot {
    pub item_id: i32,
    pub count: i64,
    pub locked: bool,
    /// The refreshes it stays locked, 20 from the draw.
    pub lock_left: i32,
}

/// Boss → page → option → stage level.
pub type AdenLabOptions = std::collections::BTreeMap<
    i32,
    std::collections::BTreeMap<i32, std::collections::BTreeMap<i32, i32>>,
>;

/// Java `RelicSummonRequest`: from a relic summon until
/// `RequestRelicsSummonCloseUI`, with no timeout.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RelicSummonRequest;

/// `PlayerPurgeHolder`: one purge category's points toward the next key, the
/// keys held, and the keys the category can still give.
///
/// Java quirks kept, in its getters: the points read 0 while no key remains
/// to be earned, and reading the remaining keys of a holder with no keys and
/// none remaining turns them into 40.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeHolder {
    pub points: i32,
    pub keys: i32,
    pub remaining_keys: i32,
}

impl PurgeHolder {
    /// `getPoints()`.
    pub fn points(&self) -> i32 {
        if self.remaining_keys == 0 {
            0
        } else {
            self.points
        }
    }

    /// `getRemainingKeys()`.
    pub fn remaining_keys(&mut self) -> i32 {
        if self.keys == 0 && self.remaining_keys == 0 {
            self.remaining_keys = 40;
        }
        self.remaining_keys
    }
}

/// Java `Player._purgePoints`: the `character_purge` rows by category.
#[derive(Component, Debug, Clone, Default)]
pub struct PurgePoints(pub std::collections::BTreeMap<i32, PurgeHolder>);

/// Java `ChallengePoint`: the enchant challenge points by group, the option
/// recharges bought with them, the option armed for the next enchant, and the
/// last failure's report for `ResetEnchantItemFailRewardInfo`.
#[derive(Component, Debug, Clone)]
pub struct ChallengePoints {
    /// `enchant_challenge_points`: points by group id.
    pub points: std::collections::BTreeMap<i32, i32>,
    /// `enchant_challenge_points_recharges`: count by `(group id, option)`.
    pub recharges: std::collections::BTreeMap<(i32, i32), i32>,
    /// `_challengePointsPendingRecharge`: `(group id, option)`, `(-1, -1)`
    /// for none.
    pub pending: (i32, i32),
    /// `_nowGroup` / `_nowPoint`, read once each.
    pub now_group: i32,
    pub now_point: i32,
}

impl Default for ChallengePoints {
    fn default() -> Self {
        Self {
            points: Default::default(),
            recharges: Default::default(),
            pending: (-1, -1),
            now_group: 0,
            now_point: 0,
        }
    }
}

impl ChallengePoints {
    /// `getChallengePointsRecharges`.
    pub fn recharges_of(&self, group_id: i32, option: i32) -> i32 {
        self.recharges
            .get(&(group_id, option))
            .copied()
            .unwrap_or(0)
    }

    /// `addChallengePointsRecharge`.
    pub fn add_recharge(&mut self, group_id: i32, option: i32, amount: i32) {
        *self.recharges.entry((group_id, option)).or_insert(0) += amount;
    }
}

/// Java `CollectionRequest`: the collection list was asked for and the window
/// not yet closed. Nothing reads it but the list request itself.
#[derive(Component, Debug, Clone, Copy)]
pub struct CollectionRequest;

/// `Player._timedHuntingZoneTask`, present while it runs: the zone it counts
/// down and the generation its `TimedHuntingMinute` firings carry.
#[derive(Component, Debug, Clone, Copy)]
pub struct TimedHuntingTask {
    pub zone_id: i32,
    pub seq: u64,
}

/// The generation of the last death `DecayTaskManager` holds a corpse clock
/// for, matched by its `PlayerDecay` firing. Gone on revive (`cancel`).
#[derive(Component, Debug, Clone, Copy)]
pub struct PlayerCorpse(pub u64);

/// The daily mission entries (`character_daily_rewards`), keyed by mission
/// id. Java reads them per handler into a cache; here they load and save
/// with the character.
#[derive(Component, Debug, Clone, Default)]
pub struct DailyMissions(pub HashMap<i32, crate::db::DailyMissionRow>);

/// Java `MissionLevelPlayerDataHolder`: the season's progress, parsed once
/// per session from `MISSION_LEVEL_PROGRESS_<season>`.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct MissionLevelProgress {
    pub level: i32,
    pub exp: i32,
    pub normal_rewards: Vec<i32>,
    pub key_rewards: Vec<i32>,
    pub special_reward: bool,
    pub bonus_reward: bool,
    pub bonus_rewards: Vec<i32>,
}

/// `Player.setVisualHair`'s variable: the beauty shop's hair style.
pub const VISUAL_HAIR_VAR: &str = "visualHairId";
/// `Player.setVisualHairColor`'s variable.
pub const VISUAL_HAIR_COLOR_VAR: &str = "visualHairColorId";
/// `Player.setVisualFace`'s variable.
pub const VISUAL_FACE_VAR: &str = "visualFaceId";

impl PlayerVariables {
    /// Java `AbstractVariables.getInt(key, default)` — a non-numeric or absent
    /// value yields the default.
    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        self.0
            .get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// Java `AbstractVariables.set(key, value)`.
    pub fn set_int(&mut self, key: &str, value: i32) {
        self.0.insert(key.to_string(), value.to_string());
    }

    /// Java `AbstractVariables.getBoolean(key, default)`.
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.0
            .get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// Java `AbstractVariables.set(key, value)` for any value; stored as its
    /// string form.
    pub fn set(&mut self, key: &str, value: impl ToString) {
        self.0.insert(key.to_string(), value.to_string());
    }

    /// Java `AbstractVariables.getString(key, null)`.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    /// Java `AbstractVariables.remove(key)`.
    pub fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// Java `StatSet.getIntegerList(key)`: the comma-separated value, empty
    /// when absent. Java throws on a non-numeric element; one is skipped here.
    pub fn get_int_list(&self, key: &str) -> Vec<i32> {
        self.0
            .get(key)
            .map(|v| v.split(',').filter_map(|s| s.parse().ok()).collect())
            .unwrap_or_default()
    }

    /// Java `StatSet.setIntegerList(key, list)`: an empty list removes the key.
    pub fn set_int_list(&mut self, key: &str, list: &[i32]) {
        if list.is_empty() {
            self.0.remove(key);
            return;
        }
        let joined: Vec<String> = list.iter().map(i32::to_string).collect();
        self.0.insert(key.to_string(), joined.join(","));
    }

    /// Java `AbstractVariables.getLong(key, default)`.
    pub fn get_long(&self, key: &str, default: i64) -> i64 {
        self.0
            .get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }
}

/// `PlayerVariables.SAYHA_GRACE_SUPPORT_ENDTIME` — until when (epoch ms) a
/// kill costs no vitality (`Attackable.onKill`'s solo branch). Set by the
/// `SayhaGraceSupport` effect.
pub const SAYHA_GRACE_SUPPORT_ENDTIME: &str = "SAYHA_GRACE_SUPPORT_ENDTIME";

/// `PlayerVariables.LIMITED_SAYHA_GRACE_ENDTIME` — until when (epoch ms) a
/// character with an empty vitality pool still earns
/// `RateLimitedSayhaGraceExpMultiplier`. Set by the `LimitedSayha` item
/// handler (71899–71901), which is not ported yet.
pub const LIMITED_SAYHA_GRACE_ENDTIME: &str = "LIMITED_SAYHA_GRACE_ENDTIME";

/// `PlayerVariables.VITALITY_ITEMS_USED_VARIABLE_NAME` — how many
/// vitality-restoring items the character has consumed this week, capped by
/// `Config.VITALITY_MAX_ITEMS_ALLOWED` and reported by `ExVitalityEffectInfo`.
pub const VITALITY_ITEMS_USED: &str = "VITALITY_ITEMS_USED";

/// `PlayerVariables.HAIR_ACCESSORY_VARIABLE_NAME` — whether the hair
/// accessory is drawn (absent = shown). Read by `CharSelectionInfo`.
pub const HAIR_ACCESSORY_ENABLED: &str = "HAIR_ACCESSORY_ENABLED";

/// `PlayerVariables.UI_KEY_MAPPING` — the client's saved key layout, stored as
/// Java stores it: the raw bytes joined by tabs (`RequestSaveKeyMapping`'s
/// `SPLIT_VAR`), replayed verbatim by `ExUISetting`.
pub const UI_KEY_MAPPING: &str = "UI_KEY_MAPPING";

/// `PlayerVariables.WORLD_CHAT_VARIABLE_NAME` — how many world-chat lines the
/// character has spent today (Java `Player.getWorldChatUsed`/`setWorldChatUsed`).
///
/// Counts **up** toward the quota rather than down from it, which is why the
/// daily reset writes `0` and not the per-day allowance: the allowance is
/// config (`WorldChatPointsPerDay`) and can change under a stored value.
pub const WORLD_CHAT_USED: &str = "WORLD_CHAT_USED";

/// `ClanMember.isRewardClaimed`'s variable: the claimed clan bonus types, a
/// `ClanRewardType` mask (all claimed when unset).
pub const CLAIMED_CLAN_REWARDS: &str = "CLAIMED_CLAN_REWARDS";
/// `Player.getClanDonationPoints()`'s variable (3 when unset).
pub const CLAN_DONATION_POINTS: &str = "CLAN_DONATION_POINTS";
/// `Player.getClanJoinTime()`'s variable: when the character last joined a
/// clan through the recruitment board (epoch ms).
pub const CLAN_JOIN_TIME: &str = "CLAN_JOIN_TIME";

/// `PlayerVariables.LAST_PLEDGE_REPUTATION_LEVEL`: the highest level that
/// already paid its clan reputation.
pub const LAST_PLEDGE_REPUTATION_LEVEL: &str = "LAST_PLEDGE_REPUTATION_LEVEL";

/// `PlayerVariables.CHAT_BACKGROUND_YELLOW` / `_BLUE`: the unlocked chat
/// backgrounds `ExChatBackgroundList` lists.
pub const CHAT_BACKGROUND_YELLOW: &str = "CHAT_BACKGROUND_YELLOW";
pub const CHAT_BACKGROUND_BLUE: &str = "CHAT_BACKGROUND_BLUE";
/// `PlayerVariables.ENABLE_CHAT_BACKGROUND` / `ACTIVE_CHAT_BACKGROUND`: what
/// `ExChatBackGroundSettingNotification` reports.
pub const ENABLE_CHAT_BACKGROUND: &str = "ENABLE_CHAT_BACKGROUND";
pub const ACTIVE_CHAT_BACKGROUND: &str = "ACTIVE_CHAT_BACKGROUND";

/// `Player.getPvpStreak()`'s variable: clan-war kills since the last death
/// to one, under `ClanWarKillMessage`.
pub const PVP_STREAK: &str = "PVP_STREAK";

/// `Player.getHonorCoins()`'s variable: the clan honor coins.
pub const HONOR_COINS: &str = "HONOR_COINS";
/// `PlayerVariables.PURGE_LAST_CATEGORY`: the purge category last hunted in
/// (1 when unset).
pub const PURGE_LAST_CATEGORY: &str = "PURGE_LAST_CATEGORY";

/// Java `Player._spirits` and `_activeElementalSpiritType`.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementalSpirits {
    /// One per element, fire to earth, `None` until `initElementalSpirits`.
    /// A slot stays `None` when the stored rows lack its element.
    pub spirits: Option<[Option<crate::db::SpiritRow>; 4]>,
    /// The active element's id, 0 before one is set.
    pub active: i32,
    /// The rows loaded with the character: what `tryLoadSpirits` reads.
    pub stored: Vec<crate::db::SpiritRow>,
}

impl ElementalSpirits {
    /// `getElementalSpirit(type)`.
    pub fn get(&self, spirit_type: i32) -> Option<&crate::db::SpiritRow> {
        let index = usize::try_from(spirit_type.checked_sub(1)?).ok()?;
        self.spirits.as_ref()?.get(index)?.as_ref()
    }

    /// Mutable [`Self::get`].
    pub fn get_mut(&mut self, spirit_type: i32) -> Option<&mut crate::db::SpiritRow> {
        let index = usize::try_from(spirit_type.checked_sub(1)?).ok()?;
        self.spirits.as_mut()?.get_mut(index)?.as_mut()
    }

    /// The rows to store: every spirit held, or `None` before init.
    pub fn rows(&self) -> Option<Vec<crate::db::SpiritRow>> {
        self.spirits
            .as_ref()
            .map(|s| s.iter().flatten().copied().collect())
    }
}

/// `PlayerVariables.DYE_POTENTIAL_DAILY_STEP` / `_COUNT` /
/// `_COUNT_ENCHANT_RESET`: the dye potential enchant's fee step (1 when
/// unset), the tries left today (20 when unset) and the resets bought.
pub const DYE_POTENTIAL_DAILY_STEP: &str = "DYE_POTENTIAL_DAILY_STEP";
pub const DYE_POTENTIAL_DAILY_COUNT: &str = "DYE_POTENTIAL_DAILY_COUNT";
pub const DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET: &str = "DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET";

/// `PlayerVariables.ELIXIRS_AVAILABLE`: elixirs drunk, each one a stat point
/// on top of the level ones (UserInfo STAT_POINTS and ELIXIR_USED).
pub const ELIXIRS_AVAILABLE: &str = "ELIXIRS_AVAILABLE";
/// `PlayerVariables.STAT_STR` … `STAT_MEN`: the stat points spent on each
/// base stat, in UserInfo's order.
pub const STAT_POINT_KEYS: [&str; 6] = [
    "STAT_STR", "STAT_DEX", "STAT_CON", "STAT_INT", "STAT_WIT", "STAT_MEN",
];

/// `PlayerVariables.SKILL_ENCHANT_STAR` + star level: the exp charged into
/// that star's pool (`Player.getSkillEnchantExp`).
pub const SKILL_ENCHANT_STAR: &str = "SKILL_ENCHANT_STAR_";
/// `PlayerVariables.SKILL_TRY_ENCHANT` + star level: the failed-try counter
/// the next failure's exp grows by (1 when unset).
pub const SKILL_TRY_ENCHANT: &str = "SKILL_TRY_ENCHANT_";

/// `PlayerVariables.AUTO_USE_SETTINGS`: the auto-play window as the client
/// last sent it — options, active, pickup, target mode, short range, potion
/// percent, respectful, pet potion percent, macro index.
pub const AUTO_USE_SETTINGS: &str = "AUTO_USE_SETTINGS";
/// `PlayerVariables.AUTO_USE_SHORTCUTS`: the `slot + page * 12` positions
/// switched on for auto use.
pub const AUTO_USE_SHORTCUTS: &str = "AUTO_USE_SHORTCUTS";

/// `PlayerVariables.FAVORITE_TELEPORTS`: the teleport window's starred ids.
pub const FAVORITE_TELEPORTS: &str = "FAVORITE_TELEPORTS";
/// The variable `ExTeleportToRaidPosition` stamps with the day's free trip.
pub const LAST_FREE_RAID_TELEPORT_TIME: &str = "LastFreeRaidTeleportTime";
/// `PlayerVariables.LAST_HUNTING_ZONE_ID`: the timed hunting zone the player
/// is in, 0 outside (`isInTimedHuntingZone`).
pub const LAST_HUNTING_ZONE_ID: &str = "LAST_HUNTING_ZONE_ID";
/// `PlayerVariables.HUNTING_ZONE_ENTRY` / `_TIME` / `_REMAIN_REFILL`, each
/// suffixed with the zone id.
pub const HUNTING_ZONE_ENTRY: &str = "HUNTING_ZONE_ENTRY_";
pub const HUNTING_ZONE_TIME: &str = "HUNTING_ZONE_TIME_";
pub const HUNTING_ZONE_REMAIN_REFILL: &str = "HUNTING_ZONE_REMAIN_REFILL_";

/// `Player._teleportLocation` and `_castingTeleportSkill`: where the
/// teleport skill's `TeleportToTeleportLocation` lands, and until when
/// `isCastingTeleportSkill` holds. Java sets the flag and sleeps the packet
/// thread for the hit time plus a second; the deadline stands in for it.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TeleportState {
    pub location: Option<(i32, i32, i32)>,
    pub casting_skill_until_ms: i64,
}

/// Java `AutoPlaySettingsHolder`, plus `Player._autoPlaying` and
/// `_resumedAutoPlay`. The client's auto-play window writes it through
/// `ExAutoPlaySetting`; `AUTO_USE_SETTINGS` keeps it across a relog.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AutoPlaySettings {
    /// `isAutoPlaying()` — the player is in the auto-play pool.
    pub active: bool,
    /// `hasResumedAutoPlay()` — the login restore sent the settings, so the
    /// client's first (disabled) `ExAutoPlaySetting` is ignored.
    pub resumed: bool,
    /// `getOptions()` — the window's option bits, echoed back as sent.
    pub options: i32,
    /// `doPickup()` — walk to and take nearby loot.
    pub pickup: bool,
    /// `isRespectfulHunting()` — skip a mob already fighting somebody else.
    pub respectful_hunting: bool,
    /// `isShortRange()` — 600 units instead of 1400.
    pub short_range: bool,
    /// 0 any / 1 monster / 2 characters / 3 npc / 4 counterattack.
    pub next_target_mode: i32,
    /// `getAutoPotionPercent()` — the HP percentage the potion is drunk under.
    pub potion_percent: i32,
    /// `getAutoPetPotionPercent()`.
    pub pet_potion_percent: i32,
}

/// Java `AutoUseSettingsHolder` — what the auto-use shortcuts switched on:
/// supply items, the two potions, buffs, attack skills and actions.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoUseSettings {
    /// Item ids (a set in Java).
    pub supply_items: Vec<i32>,
    /// Action ids (a set in Java).
    pub actions: Vec<i32>,
    /// Skills without a negative effect (a set in Java).
    pub buffs: Vec<i32>,
    /// Skills with a negative effect, cast in turn at the target. A list in
    /// Java, so the same id can be in it twice.
    pub skills: Vec<i32>,
    /// The healing potion's item id (`0` = none).
    pub potion_item: i32,
    /// The pet healing potion's item id (`0` = none).
    pub pet_potion_item: i32,
    /// `_skillIndex` — the next of `skills` to try.
    pub skill_index: usize,
}

impl AutoUseSettings {
    /// `isEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.supply_items.is_empty()
            && self.potion_item == 0
            && self.pet_potion_item == 0
            && self.skills.is_empty()
            && self.buffs.is_empty()
            && self.actions.is_empty()
    }

    /// `isAutoSkill(skillId)`.
    pub fn is_auto_skill(&self, skill_id: i32) -> bool {
        self.skills.contains(&skill_id) || self.buffs.contains(&skill_id)
    }

    /// `getNextSkillId()`: the skill at the index, wrapping to the first.
    /// Java answers `Integer.MIN_VALUE` for an empty list.
    pub fn next_skill_id(&mut self) -> i32 {
        if self.skill_index >= self.skills.len() {
            self.skill_index = 0;
        }
        self.skills
            .get(self.skill_index)
            .copied()
            .unwrap_or(i32::MIN)
    }
}

/// Panel shortcuts (Java `Player._shortCuts`), keyed by
/// `slot + page * 12` — a `BTreeMap` so `ShortCutInit` order is stable.
/// Player-only; registry logic in `model/shortcut.rs`.
#[derive(Component, Debug, Clone, Default)]
pub struct Shortcuts(pub std::collections::BTreeMap<i32, crate::model::shortcut::Shortcut>);

/// Server-stored macros (Java `Player._macros`), insertion-ordered like
/// Java's `LinkedHashMap`. `next_id` is `MacroList._macroId` (starts at
/// 1000). Player-only; registry logic in `model/shortcut.rs`.
#[derive(Component, Debug, Clone)]
pub struct Macros {
    pub next_id: i32,
    pub entries: Vec<crate::model::shortcut::Macro>,
}

/// Abnormal visual effects a GM pinned on this creature with `//ave_abnormal`,
/// independent of any buff. Java has no such component — it calls
/// `startAbnormalVisualEffect` directly, which mutates the same
/// `EffectList._abnormalVisualEffects` set the buffs feed. This port keeps the
/// buff-derived set computed (a fold, never stored), so the manual ones need
/// somewhere of their own to live.
#[derive(Component, Debug, Clone, Default)]
pub struct AdminVisuals(pub Vec<i16>);

/// GM-toggled state on a player (Java `Creature._isInvul`, `_isUndying`,
/// `Player.setInvisible`/`setSilenceMode`/`setDietMode`). Presence-based:
/// absent = every flag `false`, added on the first toggle or by the GM-startup
/// block at enter-world.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AdminFlags {
    /// `isInvul` — incoming damage is ignored entirely.
    pub invul: bool,
    /// `isUndying` — damage applies but HP never drops below 1 (no death).
    pub undying: bool,
    /// `isInvisible` — hidden from other players (`//hide`).
    pub hidden: bool,
    /// `isSilenceMode` — the GM refuses whispers. Set by `GMStartupSilence`
    /// and `//silence`; `ChatWhisper` answers the sender
    /// `THAT_PLAYER_IS_NOT_ONLINE` and delivers nothing. Not message refusal
    /// (`Player::message_refusal`), which blocks every channel.
    pub silence: bool,
    /// `isInDietMode` — weight overload is ignored. Set by `GMStartupDietMode`
    /// and `//diet`; read by [`crate::game_loop::stats::weight`], which reports penalty
    /// level 0 and "not overloaded" for a dieting GM no matter what they carry.
    pub diet: bool,
    /// `//para`'s `setBlockActions(true)` + `startParalyze()` — ORed into
    /// `abnormal::is_action_blocked`/`is_movement_disabled` beside the buff
    /// flags. Attachable to NPCs too (Java paralyzes any creature target).
    pub paralyzed: bool,
    /// `//settargetable`'s `setTargetable(false)` — `handle_action` refuses to
    /// select this creature.
    pub untargetable: bool,
}

/// The player's in-progress Monster Race bet (Java `Player._raceTickets[2]`,
/// G26.5): slot 0 = the chosen lane (1–8), slot 1 = the price tier (1–8) picked
/// through the RaceManager dialog before the ticket is bought. `0` = unset.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RaceTicket(pub [i32; 2]);

/// Object id of the last NPC this player clicked/talked to (Java
/// `Player._lastFolkNpc`, set by `NpcAction.action`). Bare (non-`npc_`-
/// prefixed) HTML bypasses like `Script ClanMaster 9000-02.htm` resolve their
/// NPC through this, as Java's `processScriptEvent` does, re-checking the
/// distance at use time. Player-only.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastFolkNpc(pub i32);

/// Java `Player._notMoveUntil`, as an absolute tick: `updateNotMoveUntil`
/// stamps it at `now + NpcTalkBlockingTime` on an NPC talk or a click on your
/// own summon. `MoveToLocation` and `RequestMoveToLocationInVehicle` refuse a
/// non-GM's walk until it passes, but only while the config is above zero.
/// Player-only.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotMoveUntil(pub u64);

/// Java's `DoorRequestHolder` script on the player: the gate a clan-hall or
/// fortress owner asked to open or close (`DoorClick`), waiting for the
/// "Would you like to open/close the gate?" answer. Holds the door's object
/// id. Player-only.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorRequest(pub i32);

/// Java `Player._questNpcObject`: the NPC of the last quest talk
/// (`Quest.notifyTalk`) or the last click on an NPC that starts a quest.
/// `processScriptEvent` falls back to it when the last folk NPC is out of
/// range. Player-only.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastQuestNpc(pub i32);

/// Java `Player._fishing` (G32): the active fishing session. `cast_seq`
/// invalidates stale scheduled reel/cast tasks — a fresh cast (or a stop) bumps
/// it, so an in-flight `FishingReel`/`FishingCast` from a superseded cast
/// no-ops. The bait location is where the bob landed, echoed in the fishing
/// packets.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FishingSession {
    pub is_fishing: bool,
    pub cast_seq: u64,
    /// `fishingWaitTime`, rolled at cast time: the pause between a reel-in
    /// and the next cast (ms).
    pub wait_time: i32,
    pub bait_x: i32,
    pub bait_y: i32,
    pub bait_z: i32,
}

/// Java `Player._observerMode` for the **plain** flavour — the Broadcasting
/// Tower's spectator seats (`bypasshandlers/Observation`). Present only while
/// observing; `return_pos` is Java's `_lastLoc`, where `leaveObserverMode` puts
/// the viewer back.
///
/// The Olympiad's spectator mode is [`OlympiadObserver`] and is deliberately a
/// different component: Java shares one flag but two enter/leave pairs and two
/// client packets, and answering the wrong one would strand a viewer.
#[derive(Component, Debug, Clone, Copy)]
pub struct Observing {
    pub return_pos: (i32, i32, i32),
}

/// Java `Player`'s olympiad fields: `_olympiadGameId`, `_inOlympiadMode`,
/// `_olympiadStart`, `_olympiadSide`, and the `_lastLoc` a fighter is ported
/// back to. Added when a game names the player (the `OlympiadGameNormal`
/// constructor sets the game id), reset by `playerStatusBack`.
#[derive(Component, Debug, Clone, Copy)]
pub struct OlympiadFighter {
    /// `-1` once reset.
    pub game_id: i32,
    pub in_mode: bool,
    pub start: bool,
    pub side: i32,
    pub last_loc: Option<(i32, i32, i32)>,
}

impl OlympiadFighter {
    /// The state `setOlympiadGameId(id)` leaves on a fresh player.
    pub fn named(game_id: i32) -> Self {
        Self {
            game_id,
            in_mode: false,
            start: false,
            side: -1,
            last_loc: None,
        }
    }
}

/// Java `Player._observerMode` + `_lastLoc` — present while a player is watching
/// an Olympiad match. Holds the location to teleport back to on exit and the
/// arena being watched (`_olympiadGameId`).
#[derive(Component, Debug, Clone, Copy)]
pub struct OlympiadObserver {
    pub return_pos: (i32, i32, i32),
    pub arena: i32,
}

/// Marks an HQ flag planted by **skill 326 "Build Advanced Headquarters"**
/// (Java `SiegeFlag._isAdvanced`). Same NPC as the basic camp (35062); the
/// flag only changes how much damage the thing takes.
///
/// **Deliberate deviation from Java** — see `docs/CUSTOM_DIST_DEVIATIONS.md`.
/// `SiegeFlagStatus.reduceHp` reads:
///
/// ```text
/// if (isAdvancedHeadquarter()) super.reduceHp(value / 2, …);
/// super.reduceHp(value, …);
/// ```
///
/// with no `else` and no `return`, so upstream an advanced HQ takes
/// `value/2 + value` — **1.5× damage**, making the noble-only skill strictly
/// worse than the basic one. This port halves, which is what the skill's name,
/// its `autoGet` place in the noble tree, and the obvious intent of that `if`
/// all say it should do.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvancedHeadquarter;

/// `SiegeFlag._canTalk` off: the tick its 20-second silence after a "Siege
/// Camp is under attack" warning ends.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiegeFlagQuiet(pub u64);

/// `ZoneBuildManager.PLAYER_LOCATIONS`: the points a GM has recorded with
/// the zone builder. Java keys the map by the `Player` object, so the list
/// is gone with the character — as this component is.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoneBuildPoints(pub Vec<(i32, i32, i32)>);

/// `PlayerAction.ADMIN_SAVE_ZONE`: the "save the zone?" dialog is open.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneSavePending;

/// `PlayerVariables.DEATH_POINT_COUNT` and its four siblings: each class
/// line's point pool, written by `Player.deleteMe` for the line's own pool
/// and read back by `EnterWorld`.
pub const DEATH_POINT_COUNT: &str = "DEATH_POINT_COUNT";
pub const BEAST_POINT_COUNT: &str = "BEAST_POINT_COUNT";
pub const ASSASSINATION_POINT_COUNT: &str = "ASSASSINATION_POINT_COUNT";
pub const LIGHT_POINT_COUNT: &str = "LIGHT_POINT_COUNT";
pub const WOLF_POINT_COUNT: &str = "WOLF_POINT_COUNT";

/// `PlayerVariables.CLASS_CHANGE_COUPON_ACTIVE` / `_ITEM_ID` — set when a
/// class-change coupon opens the window, cleared when the change goes
/// through.
pub const CLASS_CHANGE_COUPON_ACTIVE: &str = "CLASS_CHANGE_COUPON_ACTIVE";
pub const CLASS_CHANGE_COUPON_ITEM_ID: &str = "CLASS_CHANGE_COUPON_ITEM_ID";
/// `PlayerVariables.CLASS_CHANGE_HISTORY` — the key prefix, followed by a
/// class id, of the high-grade skills a coupon change left behind
/// (`id,level,subLevel` entries joined by `|`).
pub const CLASS_CHANGE_HISTORY: &str = "CLASS_CHANGE_HISTORY_";

/// The Essence class point pools on Java's `Player`: Death Knight death
/// points, Vanguard beast points, Assassin assassination points, Divine
/// Templar light points and Warg wolf points, each with its maximum.
///
/// `sent` is the pool half of `Creature._statusUpdates`, the last value
/// `computeStatusUpdate` wrote per `StatusUpdateType`: a gauge entry goes
/// into the packet only when it differs from that.
#[derive(Component, Debug, Clone)]
pub struct ClassPoints {
    pub death: i32,
    pub max_death: i32,
    pub beast: i32,
    pub max_beast: i32,
    pub assassination: i32,
    pub max_assassination: i32,
    pub light: i32,
    pub max_light: i32,
    pub wolf: i32,
    pub max_wolf: i32,
    pub sent: HashMap<u8, i32>,
}

impl Default for ClassPoints {
    /// Java's field initialisers.
    fn default() -> Self {
        Self {
            death: 0,
            max_death: 0,
            beast: 0,
            max_beast: 1000,
            assassination: 0,
            max_assassination: 100_000,
            light: 0,
            max_light: 100_000,
            wolf: 0,
            max_wolf: 1000,
            sent: HashMap::new(),
        }
    }
}

/// Java `Player`'s dual inventory: the active slot (0 = A, 1 = B) and each
/// set's paperdoll object id per slot. Present from `restoreDualInventory`
/// at enter world on (Java's sets are null before it).
#[derive(Component, Debug, Clone, Default)]
pub struct DualInventory {
    pub slot: i32,
    pub set_a: Vec<i32>,
    pub set_b: Vec<i32>,
}
