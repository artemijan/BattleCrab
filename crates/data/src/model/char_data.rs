//! A stored character row, as loaded for the selection screen
//! (`CharSelectInfoPackage`) and cached by the `InLobby` session for slot →
//! object-id mapping.

use rustc_hash::FxHashMap;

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
    pub time: i64,
    /// Augmentation from `item_variations` (life stone id + two option ids);
    /// all `0` when unaugmented.
    pub augment_mineral: i32,
    pub augment_option1: i32,
    pub augment_option2: i32,
    /// Soul crystal options from `item_special_abilities`: the two regular
    /// slots (`type` 1) and the special slot (`type` 2), `0` when empty.
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    /// The appearance from `item_variables` (`visualId`,
    /// `visualAppearanceStoneId`, `visualAppearanceLifetime`).
    pub appearance: crate::model::inventory::ItemAppearance,
    /// Elemental attributes from `item_elementals`.
    pub attributes: crate::model::attributes::ItemAttributes,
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
    /// `characters.heading` (Java `restore`'s `setHeading`).
    pub heading: i32,
    pub exp: i64,
    pub sp: i64,
    /// `characters.expBeforeDeath`, already converted to the delta the live
    /// side keeps (`Player::lost_exp_on_death`) — how much exp a resurrection
    /// can still hand back. See `db::types::PlayerSnapshot`.
    pub lost_exp_on_death: i64,
    /// `characters.onlinetime`: seconds played before this session.
    pub online_time: i64,
    pub reputation: i32,
    pub pk_kills: i32,
    /// `characters.raidbossPoints`.
    pub raidboss_points: i32,
    pub pvp_kills: i32,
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
    /// `characters.fame`.
    pub fame: i32,
    /// `characters.bookmarkslot` and the `character_tpbookmark` rows.
    pub bookmark_slot: i32,
    pub bookmarks: Vec<crate::model::TeleportBookmark>,
    /// Account-scoped `account_gsdata` "`PRIME_POINTS`" (`NCoin` balance). Loaded at
    /// selection alongside the character row; not a `characters` column.
    pub prime_points: i32,
    /// Every `account_gsdata` row of the account (Java `AccountVariables`),
    /// loaded beside `prime_points`.
    pub account_vars: Vec<(String, String)>,
    pub access_level: i32,
    pub noble: bool,
    /// `nobless` is 2: one of the Exalted.
    pub exalted: bool,
    /// `characters.faction`: 0 none, 1 good, 2 evil.
    pub faction: i32,
    /// `character_subclasses` rows for this character (class index 1..N).
    pub subclasses: Vec<crate::model::SubClass>,
    pub char_slot: i32,
    pub items: Vec<ItemRow>,
    /// `character_skills` rows: (`skill_id`, `skill_level`, `skill_sub_level`) —
    /// the sub-level is the enchant route step (0 = unenchanted).
    /// Learned skills for the **active** class index (what the login path puts
    /// in the skill book).
    pub skills: Vec<(i32, i32, i32)>,
    /// Every class index's learned skills, so a subclass switch can restore the
    /// target slot's book instead of re-deriving it.
    pub skills_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
    /// Worn hennas per class index (G17) — dyes are per-subclass in Java too.
    pub hennas_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32)>>,
    /// Shortcut bars per class index (G17).
    pub shortcuts_by_index: rustc_hash::FxHashMap<i32, Vec<crate::model::shortcut::Shortcut>>,
    /// `character_hennas` rows: (slot 1-3, dye/symbol id).
    pub hennas: Vec<(i32, i32)>,
    /// `character_recipebook` rows: recipe-list ids (dwarven/common split
    /// derived from `RecipeData` at `PlayerData::from_char`).
    pub recipe_book: Vec<i32>,
    /// `character_variables` rows: (var, val) — the `PlayerVariables` store.
    pub variables: Vec<(String, String)>,
    /// `character_daily_rewards` rows as `(reward id, status, progress,
    /// lastCompleted)` — the `DailyMissionEntries` store.
    pub daily_missions: Vec<(i32, i32, i32, i64)>,
    /// `pets` rows owned by this character — the `PlayerPets` store, keyed by
    /// collar object id.
    pub pets: Vec<crate::model::rows::PetRow>,
    /// `character_summons` rows — the servitor that was out at logout.
    pub summons: Vec<crate::model::rows::SummonRow>,
    /// `character_summon_skills_save` (every class index) and
    /// `character_pet_skills_save` (this character's collars).
    pub summon_effects: crate::model::rows::SummonEffectRows,
    /// `character_shortcuts` rows (`class_index` 0).
    pub shortcuts: Vec<crate::model::shortcut::Shortcut>,
    /// `character_macroses` rows, commands already decoded.
    pub macros: Vec<crate::model::shortcut::Macro>,
    /// `character_friends` joined with each friend's character row
    /// (`relation = 0`).
    pub friends: Vec<FriendInfo>,
    /// `characters.title` / `title_color` (Java restores the color only when
    /// it is not `PlayerAppearance.DEFAULT_TITLE_COLOR`).
    pub title: String,
    pub title_color: i32,
    /// `character_friends.memo` of every row this character owns, friends
    /// and blocks alike, keyed by the other character (Java
    /// `CharInfoTable.getFriendMemo`, read on demand there).
    pub friend_memos: Vec<(i32, String)>,
    /// The mail contact list: the names behind `character_contacts`, minus
    /// deleted characters and the owner (Java `ContactList.restore`).
    pub contacts: Vec<String>,
    /// `character_premium_items` rows: `(itemNum, itemId, itemCount,
    /// itemSender)` (Java `Player.loadPremiumItemList`).
    pub premium_items: Vec<(i32, i32, i64, String)>,
    /// `character_quests` rows grouped by quest name (Java
    /// `Quest.playerEnter`); only quests with a `<state>` row count.
    pub quests: rustc_hash::FxHashMap<String, crate::model::quest::QuestState>,
    /// `character_skills_save` reuse rows (Java `restoreEffects`, skill-reuse
    /// half). Non-expired only; converted to live `Reuses` at enter-world.
    pub skill_reuses: Vec<crate::model::rows::SkillReuseRow>,
    /// `character_skills_save` buff rows (Java `restoreEffects`, buff half).
    /// Re-applied as live `Buffs` once the character has spawned at
    /// enter-world, each with its stored remaining time.
    pub skill_buffs: Vec<crate::model::rows::SkillBuffRow>,
    /// `character_item_reuse_save` rows still running (Java
    /// `restoreItemReuse`); re-armed by `PlayerData::restore_item_reuses`.
    pub item_reuses: Vec<crate::model::rows::ItemReuseRow>,
    /// The `character_skills_save` rows of every class index **but** the
    /// active one, as `(buff rows, reuse rows)`: what Java's `restoreEffects`
    /// reads when `setActiveClass` switches to that index.
    pub effects_by_index: rustc_hash::FxHashMap<
        i32,
        (
            Vec<crate::model::rows::SkillBuffRow>,
            Vec<crate::model::rows::SkillReuseRow>,
        ),
    >,
    /// The dwarven `character_recipebook` rows of every class index but the
    /// active one (Java `restoreRecipeBook(false)` on a class switch).
    pub dwarven_recipes_by_index: rustc_hash::FxHashMap<i32, Vec<i32>>,
}

impl CharData {
    /// The sub-level of every enchanted skill, by skill id.
    #[must_use]
    pub fn skill_enchants(&self) -> FxHashMap<i32, i32> {
        self.skills
            .iter()
            .filter(|&&(_, _, sub)| sub > 0)
            .map(|&(id, _, sub)| (id, sub))
            .collect()
    }

    /// A fresh level-1 character at `(x, y, z)`, for tests and benchmarks.
    #[doc(hidden)]
    #[cfg(any(test, feature = "test-support", feature = "bench-api"))]
    #[must_use]
    pub fn for_test(object_id: i32, name: &str, account: &str, (x, y, z): (i32, i32, i32)) -> Self {
        CharData {
            object_id,
            name: name.into(),
            account_name: account.into(),
            level: 1,
            max_hp: 80,
            cur_hp: 80.0,
            max_mp: 30,
            cur_mp: 30.0,
            x,
            y,
            z,
            rec_left: 20,
            create_date: "2026-01-15".into(),
            title_color: crate::model::APPEARANCE_DEFAULT_TITLE_COLOR,
            ..Default::default()
        }
    }
}
