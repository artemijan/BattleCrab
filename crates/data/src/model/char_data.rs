use rustc_hash::FxHashMap;

#[derive(Debug, Clone)]
pub struct ItemRow {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
    pub loc: String,
    /// Paperdoll slot index when `loc == "PAPERDOLL"`; unused otherwise.
    pub loc_data: i32,
    pub custom_type1: i32,
    pub custom_type2: i32,
    pub mana_left: i32,
    pub time: i64,
    pub augment_mineral: i32,
    pub augment_option1: i32,
    pub augment_option2: i32,
    pub ensoul_options: [i32; 2],
    pub ensoul_special_option: i32,
    pub appearance: crate::model::inventory::ItemAppearance,
    pub attributes: crate::model::attributes::ItemAttributes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendInfo {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
}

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
    pub cur_cp: f64,
    pub face: i32,
    pub hair_style: i32,
    pub hair_color: i32,
    pub sex: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub exp: i64,
    pub sp: i64,
    /// `characters.expBeforeDeath` turned into the exp lost, which a
    /// resurrection can hand back.
    pub lost_exp_on_death: i64,
    /// `characters.onlinetime`: seconds played before this session.
    pub online_time: i64,
    pub reputation: i32,
    pub pk_kills: i32,
    pub raidboss_points: i32,
    pub pvp_kills: i32,
    pub rec_have: i32,
    pub rec_left: i32,
    pub clan_id: i32,
    pub clan_privs: i32,
    pub clan_create_expiry_time: i64,
    pub clan_join_expiry_time: i64,
    /// `YYYY-MM-DD`.
    pub create_date: String,
    /// 0 = never set, which becomes 5 at login.
    pub power_grade: i32,
    /// 0 = main pledge.
    pub pledge_type: i32,
    /// Non-zero marks an academy member.
    pub lvl_joined_academy: i32,
    pub apprentice: i32,
    pub sponsor: i32,
    pub race: i32,
    pub class_id: i32,
    pub base_class_id: i32,
    pub delete_time: i64,
    pub last_access: i64,
    pub vitality_points: i32,
    pub pccafe_points: i32,
    pub fame: i32,
    pub bookmark_slot: i32,
    pub bookmarks: Vec<crate::model::TeleportBookmark>,
    pub prime_points: i32,
    pub account_vars: Vec<(String, String)>,
    pub access_level: i32,
    pub noble: bool,
    pub exalted: bool,
    /// `characters.faction`: 0 none, 1 good, 2 evil.
    pub faction: i32,
    pub subclasses: Vec<crate::model::SubClass>,
    pub char_slot: i32,
    pub items: Vec<ItemRow>,
    /// `(skill id, level, sub level)` of the active class index; the sub level
    /// is the enchant step, 0 = unenchanted.
    pub skills: Vec<(i32, i32, i32)>,
    pub skills_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
    pub hennas_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32)>>,
    pub shortcuts_by_index: rustc_hash::FxHashMap<i32, Vec<crate::model::shortcut::Shortcut>>,
    /// `(slot 1-3, dye id)`.
    pub hennas: Vec<(i32, i32)>,
    pub recipe_book: Vec<i32>,
    pub variables: Vec<(String, String)>,
    pub daily_missions: Vec<(i32, i32, i32, i64)>,
    pub pets: Vec<crate::model::rows::PetRow>,
    pub summons: Vec<crate::model::rows::SummonRow>,
    pub summon_effects: crate::model::rows::SummonEffectRows,
    pub shortcuts: Vec<crate::model::shortcut::Shortcut>,
    pub macros: Vec<crate::model::shortcut::Macro>,
    pub friends: Vec<FriendInfo>,
    pub title: String,
    pub title_color: i32,
    pub friend_memos: Vec<(i32, String)>,
    pub contacts: Vec<String>,
    pub premium_items: Vec<(i32, i32, i64, String)>,
    /// Only quests with a `<state>` row count.
    pub quests: rustc_hash::FxHashMap<String, crate::model::quest::QuestState>,
    pub skill_reuses: Vec<crate::model::rows::SkillReuseRow>,
    pub skill_buffs: Vec<crate::model::rows::SkillBuffRow>,
    pub item_reuses: Vec<crate::model::rows::ItemReuseRow>,
    /// Every class index but the active one, as `(buff rows, reuse rows)`.
    pub effects_by_index: rustc_hash::FxHashMap<
        i32,
        (
            Vec<crate::model::rows::SkillBuffRow>,
            Vec<crate::model::rows::SkillReuseRow>,
        ),
    >,
    pub dwarven_recipes_by_index: rustc_hash::FxHashMap<i32, Vec<i32>>,
}

impl CharData {
    #[must_use]
    pub fn skill_enchants(&self) -> FxHashMap<i32, i32> {
        self.skills
            .iter()
            .filter(|&&(_, _, sub)| sub > 0)
            .map(|&(id, _, sub)| (id, sub))
            .collect()
    }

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
