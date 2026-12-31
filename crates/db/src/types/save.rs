use data::model::char_data::ItemRow;
use data::model::rows::{PetRow, SkillBuffRow, SkillReuseRow, SummonRow};

#[derive(Debug, Clone)]
pub struct NewItem {
    pub item_id: i32,
    pub count: i64,
    pub paperdoll_index: Option<usize>,
}

/// An initial shortcut saved at creation. For an item shortcut `id` is the item
/// id; the DB thread resolves it to the new item's object id.
#[derive(Debug, Clone, Copy)]
pub struct NewShortcut {
    pub slot: i32,
    pub page: i32,
    pub kind: data::model::shortcut::ShortcutType,
    pub id: i32,
    pub level: i32,
}

#[derive(Debug, Clone)]
pub struct NewCharacter {
    pub account: String,
    pub name: String,
    pub race: i32,
    pub class_id: i32,
    pub sex: i32,
    pub face: i32,
    pub hair_style: i32,
    pub hair_color: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub level: i32,
    pub exp: i64,
    pub max_hp: i32,
    pub max_mp: i32,
    pub skills: Vec<(i32, i32)>,
    pub items: Vec<NewItem>,
    pub shortcuts: Vec<NewShortcut>,
    pub macros: Vec<data::model::shortcut::Macro>,
    pub vitality_points: i32,
    pub variables: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub object_id: i32,
    pub level: i32,
    pub max_hp: i32,
    pub cur_hp: f64,
    pub max_cp: i32,
    pub cur_cp: f64,
    pub max_mp: i32,
    pub cur_mp: f64,
    pub face: i32,
    pub hair_style: i32,
    pub hair_color: i32,
    pub sex: i32,
    pub heading: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub exp: i64,
    pub sp: i64,
    pub reputation: i32,
    pub pvp_kills: i32,
    pub pk_kills: i32,
    pub raidboss_points: i32,
    pub rec_have: i32,
    pub rec_left: i32,
    pub race: i32,
    pub class_id: i32,
    pub base_class_id: i32,
    pub vitality_points: i32,
    pub pccafe_points: i32,
    pub fame: i32,
    pub bookmark_slot: i32,
    /// Exp before the last death, so a resurrection can hand part of it back; 0
    /// means nothing to restore. The live side holds only the lost delta.
    pub exp_before_death: i64,
    /// Seconds played, this session included; time as an offline shop does not
    /// count.
    pub online_time: i64,
    /// 1 in the world, 2 as an offline shop, 0 after leaving.
    pub online: i32,
    pub noble: bool,
    pub exalted: bool,
    pub title: String,
    pub title_color: i32,
    pub name: String,
    /// 0 none, 1 good, 2 evil.
    pub faction: i32,
}

impl PlayerSnapshot {
    #[must_use]
    pub fn of(
        p: &data::model::Player,
        pos: &data::model::components::space::Position,
        vitals: &data::model::components::stats::Vitals,
        pvitals: &data::model::components::stats::PlayerVitals,
    ) -> Self {
        // While a subclass is active the live level, exp and sp are the
        // subclass's, so the base columns are not taken from them.
        let on_base = p.class_index == 0;
        Self {
            object_id: p.object_id,
            level: if on_base { p.level } else { p.base_level },
            max_hp: vitals.max_hp,
            cur_hp: vitals.cur_hp,
            max_cp: pvitals.max_cp,
            cur_cp: pvitals.cur_cp,
            max_mp: vitals.max_mp,
            cur_mp: vitals.cur_mp,
            face: p.face,
            hair_style: p.hair_style,
            hair_color: p.hair_color,
            sex: i32::from(p.is_female),
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
            z: pos.z,
            exp: if on_base { p.exp } else { p.base_exp },
            sp: if on_base { p.sp } else { p.base_sp },
            reputation: p.reputation,
            pvp_kills: p.pvp_kills,
            pk_kills: p.pk_kills,
            raidboss_points: p.raidboss_points,
            rec_have: p.rec_have,
            rec_left: p.rec_left,
            race: p.race,
            class_id: p.class_id,
            base_class_id: p.base_class_id,
            vitality_points: if on_base {
                p.vitality_points
            } else {
                p.base_vitality_points
            },
            pccafe_points: p.pccafe_points,
            fame: p.fame,
            bookmark_slot: p.bookmark_slot,
            title: p.title.clone(),
            title_color: p.title_color,
            name: p.name.clone(),
            faction: if p.is_good {
                1
            } else if p.is_evil {
                2
            } else {
                0
            },
            exp_before_death: if p.lost_exp_on_death > 0 {
                p.exp + p.lost_exp_on_death
            } else {
                0
            },
            noble: p.is_noble,
            exalted: p.is_exalted,
            online_time: p.online_time
                + (commons::util::now_millis() - p.online_begin_ms).max(0) / 1000,
            online: 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerSaveData {
    pub base: PlayerSnapshot,
    /// Every item the character owns. The DB thread deletes any of its `items`
    /// rows that is not here.
    pub items: Vec<ItemRow>,
    /// Whether this save writes the items at all. An empty `items` would not
    /// leave them alone: it deletes them all.
    pub store_items: bool,
    pub skills: Vec<(i32, i32, i32)>,
    pub skills_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
    pub hennas_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32)>>,
    pub shortcuts_by_index: rustc_hash::FxHashMap<i32, Vec<data::model::shortcut::Shortcut>>,
    pub class_index: i32,
    pub subclasses: Vec<data::model::SubClass>,
    /// `(slot 1-3, symbol_id)` of class index 0.
    pub hennas: Vec<(i32, i32)>,
    /// `(recipe_list_id, is_dwarven)`
    pub recipe_book: Vec<(i32, bool)>,
    pub shortcuts: Vec<data::model::shortcut::Shortcut>,
    pub macros: Vec<data::model::shortcut::Macro>,
    pub bookmarks: Vec<data::model::TeleportBookmark>,
    pub quests: rustc_hash::FxHashMap<String, data::model::quest::QuestState>,
    pub skill_reuses: Vec<SkillReuseRow>,
    pub skill_buffs: Vec<SkillBuffRow>,
    pub item_reuses: Vec<data::model::rows::ItemReuseRow>,
    pub variables: Vec<(String, String)>,
    /// Upserted row by row, never deleted as a set: a row is keyed by a collar,
    /// which may be traded away.
    pub pets: Vec<PetRow>,
    /// Replaced as a set: a servitor row is keyed by its owner.
    pub summons: Vec<SummonRow>,
    /// Replaced as a set, by owner for servitors and by collar for each collar
    /// with an entry here or a `pets` row.
    pub summon_effects: data::model::rows::SummonEffectRows,
}
