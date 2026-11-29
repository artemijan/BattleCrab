//! The plain row structs the `queries` readers hand back — one per table
//! shape, with no behaviour beyond what the loader needs.

/// The `characters` columns `ExFriendDetailInfo` and `ExBlockDetailInfo`
/// read for a stored character.
#[derive(Debug, Clone, PartialEq)]
pub struct FriendDetailRow {
    pub level: i32,
    pub class_id: i32,
    pub clan_id: i32,
    /// `createDate`, `YYYY-MM-DD`.
    pub create_date: String,
    /// `lastAccess`, epoch ms.
    pub last_access: i64,
}

/// One `announcements` row (`Announcement`/`AutoAnnouncement`'s columns).
#[derive(Debug, Clone, PartialEq)]
pub struct AnnouncementRow {
    pub id: i32,
    /// `AnnouncementType` ordinal.
    pub kind: i32,
    pub initial: i64,
    pub delay: i64,
    pub repeat: i32,
    pub author: String,
    pub content: String,
}

/// One `itemsonground` row (Java `ItemsOnGroundManager`'s insert/select tuple).
///
/// `drop_time_ms` carries Java's `-1 = protected` convention verbatim; the
/// loader turns it back into "no decay scheduled".
#[derive(Debug, Clone, Copy)]
pub struct GroundItemRow {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub drop_time_ms: i64,
    pub equipable: bool,
}

/// One `character_summons` row — a servitor that was out when its owner logged
/// off, so the next login brings it back.
///
/// Unlike a pet, a servitor has no collar and no identity of its own: it is
/// recreated by **re-casting the skill that summoned it** (Java's restore is
/// literally `skill.applyEffects(player, player)`), then having its saved
/// vitals and remaining lifetime stamped back on.
#[derive(Debug, Clone)]
pub struct SummonRow {
    /// `summonSkillId` — the skill to re-cast. The player's *current* level of
    /// it is used, as Java does, so a servitor restored after a level-up comes
    /// back at the stronger tier.
    pub summon_skill_id: i32,
    pub cur_hp: i32,
    pub cur_mp: i32,
    /// `time` — seconds of lifetime left, so a servitor does not get a fresh
    /// full duration for free by relogging.
    pub remaining_secs: i32,
    /// The servitor's **own** buffs (`character_summon_skills_save`), so a
    /// Summoner's investment in their servitor is not wiped by a relog.
    /// Reuses [`SkillBuffRow`]: same relative-remaining-time semantics as the
    /// player's own buffs, frozen while offline.
    pub buffs: Vec<SkillBuffRow>,
}

/// One `character_daily_rewards` row (Java `DailyMissionPlayerEntry`):
/// `status` is `DailyMissionStatus`'s client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyMissionRow {
    pub reward_id: i32,
    pub status: i32,
    pub progress: i32,
    pub last_completed: i64,
}

/// One `character_purge` row, as `storeSubjugation` writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurgeRow {
    pub category: i32,
    pub points: i32,
    pub keys: i32,
    pub remaining_keys: i32,
}

/// One `aden_laboratory` row: a boss's progress (Java
/// `AdenLaboratoryManager.restorePlayerData`). The option strings hold
/// `boss,page,option,level` entries joined by `;`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdenLabRow {
    pub boss_id: i32,
    pub unlocked_page: i32,
    pub opened_cards: i32,
    pub drawn_options: Option<String>,
    pub confirmed_options: Option<String>,
    pub transcend_level: i32,
}

/// The `character_random_craft` row (Java `PlayerRandomCraft`): the
/// points, the Sayha roll flag and five `(item id, count, locked, lock left)`
/// slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RandomCraftRow {
    pub full_points: i32,
    pub points: i32,
    pub sayha_roll: bool,
    pub slots: [(i32, i64, bool, i32); 5],
}

/// The `achievement_box` row (Java `AchievementBoxHolder`): the slots
/// owned, the kill points, the slot being opened and when it opens, and four
/// `(state, type)` ordinal pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AchievementBoxRow {
    pub box_owned: i32,
    pub monster_points: i32,
    pub pvp_points: i32,
    pub pending_slot: i32,
    pub open_time: i64,
    pub slots: [(i32, i32); 4],
}

/// The `huntpass` row (Java `HuntPass`), keyed by account: the Season Pass
/// steps, points, claimed rewards, premium flag, Sayha's Grace sustention
/// seconds earned and used, and the unclaimed-reward alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HuntPassRow {
    pub current_step: i32,
    pub points: i32,
    pub reward_step: i32,
    pub premium: bool,
    pub premium_reward_step: i32,
    pub sayha_available: i32,
    pub sayha_used: i32,
    pub reward_alert: bool,
}

/// A `characters` row as `CharInfoTable` keeps it: id, name, and the level
/// and class `getLevelById` / `getClassIdById` read for an offline one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CharInfoRow {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
}

/// An `item_restore` row (Java `ItemPenaltyHolder`'s table).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemRestoreRow {
    pub object_id: i32,
    pub killer_obj: i32,
    /// `dateLost`, as the DATETIME text.
    pub date_lost: String,
}

/// A `prisoners` row (Java `PrisonManager`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrisonerRow {
    pub char_id: i32,
    pub zone_id: i32,
    pub sentence_time: i64,
    pub time_spent: i64,
}

/// One `character_spirits` row — Java's `ElementalSpiritDataHolder`, which
/// is also the live spirit's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpiritRow {
    /// `ElementalSpiritType` id, 1 (fire) to 4 (earth).
    pub spirit_type: i32,
    pub level: i32,
    pub stage: i32,
    pub experience: i64,
    pub attack_points: i32,
    pub defense_points: i32,
    pub crit_rate_points: i32,
    pub crit_damage_points: i32,
    pub in_use: bool,
}

impl SpiritRow {
    /// `new ElementalSpiritDataHolder(type, objectId)`: level 1, stage 1.
    pub fn new(spirit_type: i32) -> Self {
        Self {
            spirit_type,
            level: 1,
            stage: 1,
            experience: 0,
            attack_points: 0,
            defense_points: 0,
            crit_rate_points: 0,
            crit_damage_points: 0,
            in_use: false,
        }
    }
}

/// One `pets` row — a pet's saved state, keyed by the **object id of its
/// collar** (`item_obj_id`), which is what makes two collars of the same kind
/// two different pets.
///
#[derive(Debug, Clone)]
pub struct PetRow {
    pub collar_object_id: i32,
    pub name: String,
    pub level: i32,
    pub cur_hp: f64,
    pub cur_mp: f64,
    pub exp: i64,
    pub sp: i64,
    pub fed: i32,
    /// Java's `restore` column — "True restores pet on login". Set when the
    /// pet was **out** at logout, so the next login brings it back
    /// (`CharSummonTable.INIT_PET` reads exactly `restore = 'true'`).
    pub restore: bool,
    /// Essence `pet_evolves` (`Player._petEvolves`): `(index, evolve level)`
    /// once the pet has evolved. `SummonPet` picks the species by it; `None`
    /// is `EvolveLevel.None`, the collar's base species.
    pub evolve: Option<(i32, i32)>,
    /// Essence `pet_skills`: the pet's skill map as `Summon.unSummon` stores
    /// it, `(id, level)`. `Pet.restoreSkills` reads the rows and deletes them,
    /// so a summoned pet's row holds none until it is stored again.
    pub skills: Vec<(i32, i32)>,
}

/// One `character_item_reuse_save` row (Java `storeItemReuseDelay`):
/// `systime_ms` is the absolute wall-clock end (`TimeStamp.getStamp()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemReuseRow {
    pub item_id: i32,
    pub item_obj_id: i32,
    pub reuse_delay: i32,
    pub systime_ms: i64,
}

/// One `character_skills_save` reuse row (Java `Player.storeEffect`'s
/// `restore_type = 1` half). `systime_ms` is the **absolute** wall-clock end
/// time (Java `TimeStamp.getStamp()`), so cooldowns decay by real elapsed time
/// across a relog/restart; the game side converts it to/from a game tick.
#[derive(Debug, Clone, Copy)]
pub struct SkillReuseRow {
    /// The reuse-map key (Java `getReuseHashCode()`): the reuse group id, or the
    /// skill id when the skill has no group. Stored in the `skill_id` column —
    /// Java-schema-compatible for the (common) ungrouped case, and the value the
    /// `Reuses` map is re-keyed by on restore.
    pub reuse_key: i32,
    pub skill_level: i32,
    /// Full reuse duration ms (`reuse_delay` column / `SkillReuse::total_ms`).
    pub reuse_delay: i32,
    /// Absolute wall-clock instant the cooldown ends (`systime` column, ms).
    pub systime_ms: i64,
}

/// One `character_skills_save` **buff** row (Java `Player.storeEffect`'s
/// `restore_type = 0` half). Unlike a reuse row this stores a *relative*
/// `remaining_time` (seconds left at logout), never an absolute instant:
/// Java's `restoreEffects` feeds it straight back into
/// `skill.applyEffects(this, this, false, remainingTime)`, so a buff's
/// countdown is **frozen while the character is offline**. Buffs deliberately
/// do not decay across the offline gap the way cooldowns (which carry an
/// absolute `systime`) do.
#[derive(Debug, Clone, Copy)]
pub struct SkillBuffRow {
    pub skill_id: i32,
    pub skill_level: i32,
    /// Seconds of buff time left (`remaining_time` column, Java
    /// `BuffInfo.getTime()`).
    pub remaining_time_secs: i32,
}

/// The `messages` columns, flattened for binding. Booleans go to the DB as the
/// strings `'true'`/`'false'` exactly like Java (the column is an enum there).
#[derive(Debug, Clone)]
pub struct MailRow {
    pub message_id: i32,
    pub sender_id: i32,
    pub receiver_id: i32,
    pub subject: String,
    pub content: String,
    pub expiration: i64,
    pub req_adena: i64,
    pub has_attachments: bool,
    pub unread: bool,
    pub deleted_by_sender: bool,
    pub deleted_by_receiver: bool,
    pub send_by_system: i32,
    pub returned: bool,
}

/// One freighted item destined for an **offline** character's `items` rows
/// (`loc = FREIGHT`) — the cross-character package send.
#[derive(Debug, Clone)]
pub struct FreightItemRow {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
}

/// One `castle_manor_production` row — a seed the manor sells.
#[derive(Debug, Clone)]
pub struct ManorProductionRow {
    pub castle_id: i32,
    pub seed_id: i32,
    pub amount: i64,
    pub start_amount: i64,
    pub price: i64,
    pub next_period: bool,
}

/// One `castle_manor_procure` row — a crop the manor buys back.
#[derive(Debug, Clone)]
pub struct ManorProcureRow {
    pub castle_id: i32,
    pub crop_id: i32,
    pub amount: i64,
    pub start_amount: i64,
    pub price: i64,
    pub reward_type: i32,
    pub next_period: bool,
}

/// One `siege_clans` row — a clan registered for a castle's siege.
#[derive(Debug, Clone)]
pub struct SiegeClanRow {
    pub castle_id: i32,
    pub clan_id: i32,
    pub kind: i32,
}

/// One `clanhall` row — a hall's persisted ownership.
#[derive(Debug, Clone)]
pub struct ClanHallRow {
    pub id: i32,
    pub owner_id: i32,
    pub paid_until: i64,
}

/// One `clanhall_auctions_bidders` row — a clan's standing bid.
#[derive(Debug, Clone)]
pub struct ClanHallBidRow {
    pub hall_id: i32,
    pub clan_id: i32,
    pub bid: i64,
    pub bid_time: i64,
}

/// One `residence_functions` row — an active hall function upgrade.
#[derive(Debug, Clone)]
pub struct ResidenceFunctionRow {
    pub residence_id: i32,
    pub func_id: i32,
    pub level: i32,
    pub expiration: i64,
}

/// One `olympiad_nobles` row — a noble's persisted Olympiad record.
#[derive(Debug, Clone)]
pub struct OlympiadNobleRow {
    pub char_id: i32,
    pub class_id: i32,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
    pub comp_lost: i32,
    pub comp_drawn: i32,
    pub comp_done_week: i32,
}

/// One day `TaskBirthday` checks: the `MM-DD` the `create_date` must end in,
/// and the year whose anniversary it is (the age is measured against that).
#[derive(Debug, Clone)]
pub struct BirthdayDay {
    /// `"MM-DD"`, zero-padded — Java's `"%-" + getNum(month + 1) + "-" + getNum(day)`.
    pub month_day: String,
    pub year: i32,
}

/// One character of `RankManager`'s total ranking, best first, as
/// [`super::command::DbCommand::LoadCharacterRanking`] reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharRankRow {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    /// `characters.base_class`.
    pub class_id: i32,
    pub race: i32,
    pub clan_id: i32,
    /// The place in the same query over the character's race alone
    /// (`loadRaceRank`).
    pub race_rank: i32,
    /// The place in the same query over the character's base class alone
    /// (`loadClassRank`).
    pub class_rank: i32,
}

/// One character of `RankManager`'s PvP ranking, by total kills then online
/// time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PvpRankRow {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    /// `characters.base_class`.
    pub class_id: i32,
    pub race: i32,
    pub clan_id: i32,
    /// `characters.kills` / `.deaths`.
    pub kills: i32,
    pub deaths: i32,
    /// `characters.pvpkills`, the list's points.
    pub points: i32,
    /// The place in the exp ranking over the character's race alone.
    pub race_rank: i32,
}

/// One noble of `RankManager`'s olympiad ranking, by this cycle's points.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OlyRankRow {
    pub char_id: i32,
    pub name: String,
    pub clan_id: i32,
    pub level: i32,
    /// `characters.base_class`.
    pub class_id: i32,
    pub won: i32,
    pub lost: i32,
    pub drawn: i32,
    pub points: i32,
    /// The `heroes` row's `count` and `legend_count`, 0 for a noble never
    /// a hero.
    pub hero_count: i32,
    pub legend_count: i32,
}

/// One hero of `RankManager`'s hero list, with the last cycle's record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeroRankRow {
    pub name: String,
    pub clan_id: i32,
    pub race: i32,
    pub male: bool,
    pub base_class: i32,
    pub level: i32,
    pub legend_count: i32,
    pub won: i32,
    pub lost: i32,
    pub drawn: i32,
    pub points: i32,
}

/// One pet of `RankManager`'s pet ranking, by pet exp.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PetRankRow {
    /// The collar's object id.
    pub item_obj_id: i32,
    /// The collar's item id.
    pub item_id: i32,
    /// `pets.name`, `None` when unset.
    pub name: Option<String>,
    pub level: i32,
    pub owner_id: i32,
    pub owner_name: String,
    pub owner_race: i32,
    pub owner_level: i32,
    pub clan_id: i32,
}

/// Every list `RankManager.update` reads, best first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RankingRows {
    /// By exp.
    pub chars: Vec<CharRankRow>,
    /// The same characters by total kills.
    pub pvp: Vec<PvpRankRow>,
    pub clans: Vec<ClanRankRow>,
    pub olympiad: Vec<OlyRankRow>,
    pub heroes: Vec<HeroRankRow>,
    pub pets: Vec<PetRankRow>,
}

/// The ranks `ExOlympiadMyRankingInfo` reads for one noble:
/// `(place, won, lost, drawn, points)` in its base class's first 500, all 0
/// when absent.
pub type OlyPlace = (i32, i32, i32, i32, i32);

/// One clan of `RankManager`'s clan ranking, by clan exp.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClanRankRow {
    pub clan_id: i32,
    pub clan_name: String,
    pub clan_level: i32,
    pub leader_name: String,
    pub leader_level: i32,
    pub exp: i64,
}

/// One character found by [`super::command::DbCommand::LoadBirthdays`].
#[derive(Debug, Clone)]
pub struct BirthdayMatch {
    pub char_id: i32,
    pub name: String,
    /// `characters.create_date`, `YYYY-MM-DD` — only the year is read back.
    pub create_date: String,
    /// The year whose anniversary this is, from the day that matched.
    pub year: i32,
}

/// One pending `custom_mail` row — the table an operator writes into to hand a
/// character mail from outside the game.
#[derive(Debug, Clone)]
pub struct CustomMailRow {
    /// The timestamp column, half of the composite key. Kept as the string the
    /// DB returns so the delete matches byte-for-byte.
    pub date: String,
    pub receiver: i32,
    pub subject: String,
    pub message: String,
    /// `itemId count enchant;itemId count;itemId…` — see `parse_item_list`.
    pub items: String,
}

/// One `olympiad_nobles_eom` row — the end-of-cycle snapshot the Grand Olympiad
/// Manager's class leaderboard reads (`OlympiadShowMonthlyWinners = True` here, so
/// the board shows the *last completed* cycle rather than the live one). `name`
/// comes from the `characters` join Java's query does.
#[derive(Debug, Clone)]
pub struct OlympiadEomRow {
    pub class_id: i32,
    pub name: String,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
    pub comp_lost: i32,
}

/// One `heroes` row (`played = 1`) — a currently-crowned hero.
#[derive(Debug, Clone)]
pub struct HeroRow {
    pub char_id: i32,
    pub class_id: i32,
    /// How many times this character has been a hero (Java `count`).
    pub count: i32,
    /// The hero's character name + clan id (for the `ExHeroList` display),
    /// resolved via a join at load and from the noble/player at crown time. Not
    /// persisted — the `heroes` table has no such columns.
    pub name: String,
    pub clan_id: i32,
    /// The hero's words (`heroes.message`), shown atop the hero diary window.
    pub message: String,
    /// `heroes.claimed` (a `'true'`/`'false'` string column): whether the crowned
    /// character has collected the status at the Monument of Heroes. Java's
    /// `Hero.isHero` — the predicate that grants hero status at login — is
    /// crowned **and** claimed; `isUnclaimedHero` is crowned and not.
    pub claimed: bool,
}

/// One `cursed_weapons` row — the persisted wielder state of a cursed weapon.
#[derive(Debug, Clone)]
pub struct CursedWeaponRow {
    pub item_id: i32,
    pub char_id: i32,
    pub player_reputation: i32,
    pub player_pk_kills: i32,
    pub nb_kills: i32,
    pub end_time: i64,
}

/// One `relics` row (Java `PlayerRelicData`): an account's relic, keyed by
/// id and index. `count` is the copies beyond the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelicRow {
    pub relic_id: i32,
    pub level: i32,
    pub count: i32,
    pub index: i32,
    pub summon_time: i64,
}

/// One `relic_collections` row (Java `PlayerRelicCollectionData`): a relic
/// registered in a collection's slot `index`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelicCollectionRow {
    pub collection_id: i32,
    pub relic_id: i32,
    pub level: i32,
    pub index: i32,
}

/// One `item_transaction_history` row: a private store sale (Java
/// `PrivateStoreHistoryManager.ItemHistoryTransaction`). Also the in-memory
/// record, `World::store_history`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemTransactionRow {
    /// Epoch ms; the table's primary key.
    pub created_time: i64,
    pub item_id: i32,
    /// 0 a sell store's sale, 1 a buy store's.
    pub transaction_type: i32,
    pub enchant_level: i32,
    /// The whole sale's price.
    pub price: i64,
    pub count: i64,
}

/// One `character_gacha_history` row (Java `GachaItemTimeStampHolder`'s
/// stored half): a unique gacha roll's reward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GachaHistoryRow {
    pub char_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant: i32,
    /// `UniqueGachaRank`'s client id: 1 UR, 2 SR, 3 R.
    pub rank: i32,
    /// The roll's second, times 1000, plus the roll's index in its game.
    pub receive_time: i64,
}

/// One `black_coupon` row (Java `ItemRestoreHolder`'s stored half): an item
/// a failed enchant destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlackCouponRow {
    pub owner_id: i32,
    pub item_id: i32,
    pub enchant_level: i32,
    /// When it was destroyed, epoch millis.
    pub add_time: i64,
}

/// One `clan_dungeon_ranking` row with what `CharInfoTable` would tell
/// about its character (0s for a deleted one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClanDungeonRankingRow {
    pub char_id: i32,
    pub points: i32,
    pub class_id: i32,
    pub race: i32,
    pub level: i32,
    pub clan_id: i32,
}

/// One `mable_game` row (Java `MableGamePlayerState`'s stored half), by
/// account.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MableRow {
    pub account_name: String,
    pub round: i32,
    pub current_cell_id: i32,
    pub remain_common_dice: i32,
    pub remain_prison_rolls: i32,
}

/// One side of a revenge entry: the killer or the victim as they were.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RevengePlayer {
    pub name: String,
    /// The clan's name, empty without one.
    pub clan: String,
    pub level: i32,
    pub race: i32,
    pub class_id: i32,
}

/// One `character_revenge_history` row without its `charId` (Java
/// `RevengeHistoryHolder`). Also the in-memory entry,
/// `World::revenge_history`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RevengeRow {
    /// `RevengeType` ordinal: 0 own help request, 1 revenge, 2 help request.
    pub kind: i32,
    pub killer: RevengePlayer,
    pub victim: RevengePlayer,
    pub shared: bool,
    pub show_location_remaining: i32,
    pub teleport_remaining: i32,
    pub shared_teleport_remaining: i32,
    /// Epoch ms.
    pub kill_time: i64,
    /// Epoch ms, 0 if never shared.
    pub share_time: i64,
}

/// One `world_exchange_items` row (Java `WorldExchangeManager`'s
/// `REPLACE INTO`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldExchangeRow {
    pub world_exchange_id: i64,
    pub item_object_id: i32,
    pub item_status: i32,
    pub category_id: i32,
    pub price: i64,
    pub old_owner_id: i32,
    pub start_time: i64,
    pub end_time: i64,
}
