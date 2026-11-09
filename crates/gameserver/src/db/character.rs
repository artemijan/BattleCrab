//! A stored character row, as loaded for the selection screen
//! (`CharSelectInfoPackage`) and cached by the `InLobby` session for slot →
//! object-id mapping.

/// One row of the `items` table (`Item`/`ItemInfo` as stored). Owner-scoped —
/// `owner_id` isn't kept here since rows always arrive already grouped by
/// character.
#[derive(Debug, Clone)]
pub struct ItemRow {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
    /// `ItemLocation` name (`"INVENTORY"`, `"PAPERDOLL"`, …) as stored.
    pub loc: String,
    /// Paperdoll slot index when `loc == "PAPERDOLL"`; unused otherwise.
    pub loc_data: i32,
    pub custom_type1: i32,
    pub custom_type2: i32,
    pub mana_left: i32,
    /// Java `Item._time`: the epoch millis a time-limited item expires at,
    /// `-1` (or `0` on old rows) when permanent.
    pub time: i64,
    /// Augmentation from `item_variations` (life stone id + three option ids);
    /// all `0` when unaugmented.
    pub augment_mineral: i32,
    pub augment_option1: i32,
    pub augment_option2: i32,
    pub augment_option3: i32,
    /// Soul crystal options from `item_special_abilities`: the two regular
    /// slots (`type` 1) and the special slot (`type` 2), `0` when empty.
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    /// `item_variables` "transmogId", `0` when unset.
    pub transmog_id: i32,
    /// `item_variables` "blessed".
    pub blessed: bool,
    /// `item_variables` "visualId", `0` when unset.
    pub visual_id: i32,
    /// `item_variables` "visualAppearanceStoneId", `0` when unset.
    pub visual_stone_id: i32,
    /// `item_elementals`, in `elemType` order.
    pub elementals: crate::model::inventory::Elementals,
}

/// One `character_friends` row joined with the friend's character row
/// (Java reads the extra columns through `CharInfoTable` on demand).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendInfo {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
}

/// One row of the `characters` table, restored for character selection.
#[derive(Debug, Clone, Default)]
pub struct CharData {
    pub object_id: i32,
    pub name: String,
    pub account_name: String,
    pub level: i32,
    pub max_hp: i32,
    pub cur_hp: f64,
    pub max_mp: i32,
    pub cur_mp: f64,
    /// `characters.curCp` — Java `Player.restore` reads `curCp` alongside
    /// `curHp`/`curMp` and replays it through `setCurrentCp` once stats are
    /// initialized. `maxCp` is recomputed from the template at spawn, so only
    /// the current value is restored here.
    pub cur_cp: f64,
    pub face: i32,
    pub hair_style: i32,
    pub hair_color: i32,
    pub sex: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub exp: i64,
    pub sp: i64,
    /// `characters.expBeforeDeath`, already converted to the delta the live
    /// side keeps (`Player::lost_exp_on_death`) — how much exp a resurrection
    /// can still hand back. See [`crate::db::types::PlayerSnapshot`].
    pub lost_exp_on_death: i64,
    pub reputation: i32,
    pub pk_kills: i32,
    /// `characters.raidbossPoints`.
    pub raidboss_points: i32,
    pub pvp_kills: i32,
    /// `characters.kills` / `.deaths`.
    pub total_kills: i32,
    pub total_deaths: i32,
    /// `character_reco_bonus.rec_have` / `.rec_left` (a separate table, not
    /// `characters`). Loaded by `db::load_reco_bonus`; 0/0 when the row is
    /// absent (Java `Player.loadRecommendations` leaves the field defaults).
    pub rec_have: i32,
    pub rec_left: i32,
    pub clan_id: i32,
    /// `characters.clan_privs` (the leader's is the all-bits mask).
    pub clan_privs: i32,
    /// `characters.clan_create_expiry_time` (10-day recreate cooldown).
    pub clan_create_expiry_time: i64,
    /// `characters.clan_join_expiry_time` (1-day rejoin penalty after
    /// leaving/being ousted from a clan).
    pub clan_join_expiry_time: i64,
    /// `characters.create_date` (`YYYY-MM-DD`) — the character's birthday,
    /// read by the `/mybirthday` user command.
    pub create_date: String,
    /// `characters.power_grade` (clan rank; 0 = never set → 5 at login).
    pub power_grade: i32,
    /// `characters.subpledge` (sub-unit membership; 0 = main pledge).
    pub pledge_type: i32,
    /// `characters.lvl_joined_academy` — non-zero marks an academy member.
    pub lvl_joined_academy: i32,
    /// `characters.apprentice` / `characters.sponsor` — the mentorship pair.
    pub apprentice: i32,
    pub sponsor: i32,
    pub race: i32,
    pub class_id: i32,
    pub base_class_id: i32,
    pub delete_time: i64,
    pub last_access: i64,
    pub vitality_points: i32,
    /// `characters.pccafe_points` (PC bang loyalty points; capped by
    /// `PC_CAFE_MAX_POINTS`). Character-scoped like vitality.
    pub pccafe_points: i32,
    /// `characters.title` and `title_color` (Java `restore`: the title, and the
    /// color when it is not `PlayerAppearance.DEFAULT_TITLE_COLOR`).
    pub title: String,
    pub title_color: i32,
    /// `characters.faction`: 1 Good, 2 Evil, else neither.
    pub faction: i32,
    /// `characters.language`, as stored (`NULL` for a character that never
    /// had one).
    pub language: Option<String>,
    /// `character_transmogs` rows by item id: `true` for the account's rows,
    /// `false` for the character's; enter-world keeps the side
    /// `TransmogShareAccount` names.
    pub transmogs: Vec<(bool, i32)>,
    /// Account-scoped `account_gsdata` "PRIME_POINTS" (NCoin balance). Loaded at
    /// selection alongside the character row; not a `characters` column.
    pub prime_points: i32,
    /// Every `account_gsdata` row of the account (Java `AccountVariables`),
    /// loaded beside `prime_points`.
    pub account_vars: Vec<(String, String)>,
    /// The account's `collections` rows as `(collectionId, itemId, index)`,
    /// ordered by index (Java `restoreCollections`).
    pub collections: Vec<(i32, i32, i32)>,
    /// The account's `collection_favorites` ids.
    pub collection_favorites: Vec<i32>,
    /// The account's `relics` and `relic_collections` rows.
    pub relics: Vec<crate::db::RelicRow>,
    pub relic_collections: Vec<crate::db::RelicCollectionRow>,
    /// `aden_laboratory` rows (Java `restorePlayerData`).
    pub aden_lab: Vec<crate::db::AdenLabRow>,
    /// The `character_random_craft` row, if any (Java
    /// `PlayerRandomCraft.restore`).
    pub random_craft: Option<crate::db::RandomCraftRow>,
    /// The `achievement_box` row, if any (Java `AchievementBoxHolder.restore`).
    pub achievement_box: Option<crate::db::AchievementBoxRow>,
    /// The account's `huntpass` row, if any (Java `HuntPass.restoreHuntPass`).
    pub hunt_pass: Option<crate::db::HuntPassRow>,
    /// The `prisoners` row, if any (Java `PrisonManager.loadPrisonerFromDB`).
    pub prisoner: Option<crate::db::PrisonerRow>,
    /// `item_restore` rows (Java `restoreItemPenaltyList`), in table order.
    pub item_restore: Vec<crate::db::ItemRestoreRow>,
    pub access_level: i32,
    pub noble: bool,
    /// `character_subclasses` rows for this character (class index 1..N).
    pub subclasses: Vec<crate::model::SubClass>,
    pub char_slot: i32,
    pub items: Vec<ItemRow>,
    /// `character_skills` rows: (skill_id, skill_level, skill_sub_level) —
    /// the sub-level is the enchant route step (0 = unenchanted).
    /// Learned skills for the **active** class index (what the login path puts
    /// in the skill book).
    pub skills: Vec<(i32, i32, i32)>,
    /// Every class index's learned skills, so a subclass switch can restore the
    /// target slot's book instead of re-deriving it.
    pub skills_by_index: std::collections::HashMap<i32, Vec<(i32, i32, i32)>>,
    /// Worn hennas per class index (G17) — dyes are per-subclass in Java too.
    pub hennas_by_index: std::collections::HashMap<i32, Vec<(i32, i32)>>,
    /// Shortcut bars per class index (G17).
    pub shortcuts_by_index: std::collections::HashMap<i32, Vec<crate::model::shortcut::Shortcut>>,
    /// `character_hennas` rows: (slot 1-3, dye/symbol id).
    pub hennas: Vec<(i32, i32)>,
    /// `character_recipebook` rows: recipe-list ids (dwarven/common split
    /// derived from `RecipeData` at `PlayerData::from_char`).
    pub recipe_book: Vec<i32>,
    /// `character_variables` rows: (var, val) — the `PlayerVariables` store.
    pub variables: Vec<(String, String)>,
    /// `pets` rows owned by this character — the `PlayerPets` store, keyed by
    /// collar object id.
    pub pets: Vec<crate::db::PetRow>,
    /// `character_summons` rows — the servitor that was out at logout.
    pub summons: Vec<crate::db::SummonRow>,
    /// `character_daily_rewards` rows.
    pub daily_missions: Vec<crate::db::DailyMissionRow>,
    /// `character_purge` rows (Java `restoreSubjugation`).
    pub purge: Vec<crate::db::PurgeRow>,
    /// `enchant_challenge_points` `(group, points)` and
    /// `enchant_challenge_points_recharges` `(group, option, count)` rows
    /// (Java `restoreChallengePoints`).
    pub challenge_points: Vec<(i32, i32)>,
    pub challenge_recharges: Vec<(i32, i32, i32)>,
    /// `character_potens` `(slot, poten, level, exp, unlock)` rows (Java
    /// `restoreDyePoten`/`storeDyePoten`).
    pub henna_potens: Vec<(i32, i32, i32, i32, i32)>,
    /// `character_spirits` rows (Java `tryLoadSpirits`).
    pub spirits: Vec<crate::db::SpiritRow>,
    /// `character_shortcuts` rows (class_index 0).
    pub shortcuts: Vec<crate::model::shortcut::Shortcut>,
    /// `character_macroses` rows, commands already decoded.
    pub macros: Vec<crate::model::shortcut::Macro>,
    /// `character_friends` joined with each friend's character row
    /// (`relation = 0`).
    pub friends: Vec<FriendInfo>,
    /// `ContactList.restore`'s names (`character_contacts`).
    pub contacts: Vec<String>,
    /// `restoreSurveillanceList`'s target ids (`character_surveillances`).
    pub surveillances: Vec<i32>,
    /// `loadPremiumItemList`: `(itemNum, itemId, itemCount, itemSender)`.
    pub premium_items: Vec<(i32, i32, i64, String)>,
    /// `character_quests` rows grouped by quest name (Java
    /// `Quest.playerEnter`); only quests with a `<state>` row count.
    pub quests: std::collections::HashMap<String, crate::model::quest::QuestState>,
    /// `character_skills_save` reuse rows (Java `restoreEffects`, skill-reuse
    /// half). Non-expired only; converted to live `Reuses` at enter-world.
    pub skill_reuses: Vec<crate::db::SkillReuseRow>,
    /// `character_item_reuse_save` rows (Java `restoreItemReuse`), unfiltered:
    /// the restore applies Java's 10 ms floor.
    pub item_reuses: Vec<crate::db::ItemReuseRow>,
    /// `character_skills_save` buff rows (Java `restoreEffects`, buff half).
    /// Re-applied as live `Buffs` once the character has spawned at
    /// enter-world, each with its stored remaining time.
    pub skill_buffs: Vec<crate::db::SkillBuffRow>,
}
