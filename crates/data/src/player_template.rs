//! Port of `data/xml/PlayerTemplateData` — per-class base data from
//! `data/stats/players/templates/**/*.xml` (`StartingClass`, `1stClass` …
//! `4rthClass`, `Ertheia`, `BalthusKnights`). G3 needs the creation-screen
//! stats (base STR/DEX/…), the level-1 HP/MP, and the creation spawn points.
//!
//! The per-level tables are sized by `ExperienceData.getMaxLevel()` (Java's
//! `MAX_LEVEL`, one above the cap), and a `<level val>` past `MAX_LEVEL - 1`
//! ends that file's `lvlUpgainData`. A file that stops short of the cap has its
//! remaining levels extrapolated, exactly as Java's "Generate missing stats
//! automatically" loop does.

use crate::model::inventory::PaperdollSlot;
use commons::number::ToNumber;
use commons::util::lookup;
use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

use crate::enums::Race;

pub const TEMPLATES_DIR: &str = "data/stats/players/templates";

/// The creatable base classes and their race / mage flag (from `ClassId`).
/// Only these can be created; `NewCharacter` offers exactly this set.
pub const CREATABLE_CLASSES: &[(i32, Race, bool)] = &[
    (0, Race::Human, false),     // Human Fighter
    (10, Race::Human, true),     // Human Mystic
    (18, Race::Elf, false),      // Elven Fighter
    (25, Race::Elf, true),       // Elven Mystic
    (31, Race::DarkElf, false),  // Dark Fighter
    (38, Race::DarkElf, true),   // Dark Mystic
    (44, Race::Orc, false),      // Orc Fighter
    (49, Race::Orc, true),       // Orc Mystic
    (53, Race::Dwarf, false),    // Dwarven Fighter
    (123, Race::Kamael, false),  // Male Soldier
    (124, Race::Kamael, false),  // Female Soldier
    (182, Race::Ertheia, false), // Ertheia Fighter
    (183, Race::Ertheia, true),  // Ertheia Wizard
];

#[must_use]
pub fn creatable_race(class_id: i32) -> Option<Race> {
    CREATABLE_CLASSES
        .iter()
        .find(|(id, _, _)| *id == class_id)
        .map(|(_, r, _)| *r)
}

/// The race of a new Balthus Knight: the Ertheia of 190 and 191, else the one
/// they chose, as those classes have none of their own.
///
/// F253: Java takes any race with any class, and an Orc archer would find no
/// way on in the halls of the powers.
#[must_use]
pub fn balthus_race(class_id: i32, chosen: i32) -> Option<Race> {
    use Race::{DarkElf, Dwarf, Elf, Ertheia, Human, Kamael, Orc};
    let races: &[Race] = match class_id {
        139 | 145 | 146 => &[Human, Elf, DarkElf],
        140 => &[Human, Orc, Dwarf, Kamael],
        141 => &[Human, Elf, DarkElf, Dwarf],
        142 | 143 => &[Human, Elf, DarkElf, Kamael],
        144 => &[Human, Elf, DarkElf, Orc],
        190 | 191 => &[Ertheia],
        _ => &[],
    };
    races.iter().copied().find(|r| r.ordinal() == chosen)
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PlayerTemplate {
    pub class_id: i32,
    pub base_str: i32,
    pub base_dex: i32,
    pub base_con: i32,
    pub base_int: i32,
    pub base_wit: i32,
    pub base_men: i32,
    pub base_luc: i32,
    pub base_cha: i32,
    /// Per-level max HP/MP/CP (`lvlUpgainData`), indexed by level.
    pub hp_table: Vec<f64>,
    pub mp_table: Vec<f64>,
    pub cp_table: Vec<f64>,
    /// Per-level passive HP/MP/CP regen (`lvlUpgainData`'s `hpRegen`/`mpRegen`/
    /// `cpRegen`), indexed by level.
    pub hp_regen_table: Vec<f64>,
    pub mp_regen_table: Vec<f64>,
    pub cp_regen_table: Vec<f64>,
    // Base combat stats — the naked-class bases the stat finalizers build on
    // (modifiers/items fold in downstream, `model::calc_*` / `ItemStats`).
    pub base_p_atk: i32,
    pub base_p_atk_spd: i32,
    pub base_m_atk: i32,
    pub base_m_atk_spd: i32,
    pub base_crit_rate: i32,
    pub base_m_crit_rate: i32,
    /// `basePSkillCritRate`; no template sets it, so every class has Java's
    /// default of 5.
    pub base_p_skill_crit_rate: i32,
    pub base_atk_range: i32,
    /// Sum of the base armor-slot defenses / jewel defenses.
    pub base_p_def: i32,
    pub base_m_def: i32,
    /// Per-slot naked defense (Java `PlayerTemplate._baseSlotDef` /
    /// `getBaseDefBySlot`), keyed by `PaperdollSlot as usize`. The pDef/mDef
    /// finalizers subtract the occupied slots' entries from the summed base so
    /// worn gear *replaces* the naked slot defense rather than stacking on it.
    pub base_def_by_slot: FxHashMap<usize, i32>,
    // Movement (before the run-speed multiplier).
    pub base_run_spd: i32,
    pub base_walk_spd: i32,
    pub base_swim_run_spd: i32,
    pub base_swim_walk_spd: i32,
    /// `<baseSafeFall>`, Java `getSafeFallHeight()` (`set.getInt("baseSafeFall",
    /// 333)`): the drop a fall may have before it hurts. Every Salvation template
    /// declares it, 180 to 500 by class.
    pub base_safe_fall: i32,
    /// `<baseBreath>`, Java `getBaseBreath()` (`baseBreath`, default 100): the
    /// base of `Stat.BREATH`, a percentage of the 60 s breath gauge (80 to 150
    /// by class).
    pub base_breath: i32,
    /// Collision box, **per gender** — the dist gives every class both a
    /// `<collisionMale>` and a `<collisionFemale>`, and they differ (a female
    /// Human Fighter is 7.5/22.8 against the male 9/23.5). Collision feeds cast
    /// range, `position`'s height checks and `CharInfo`, so reading the male
    /// box for both sexes is visible, not cosmetic.
    ///
    /// Use [`PlayerTemplate::collision`] rather than these directly.
    pub collision_radius: f64,
    pub collision_height: f64,
    pub collision_radius_female: f64,
    pub collision_height_female: f64,
    /// Random spawn points offered at creation.
    pub creation_points: Vec<(i32, i32, i32)>,
}

impl PlayerTemplate {
    #[must_use]
    pub fn race(&self) -> Option<Race> {
        creatable_race(self.class_id)
    }

    /// `(radius, height)` for the given sex — Java
    /// `PlayerTemplate.getCollisionRadius()`/`getCollisionHeight()`, which
    /// branch on `appearance.isFemale()`.
    ///
    /// Falls back to the male box when a template carries no
    /// `<collisionFemale>`, so a datapack that omits it degrades to the old
    /// behaviour rather than to a zero-size cylinder.
    #[must_use]
    pub fn collision(&self, is_female: bool) -> (f64, f64) {
        if is_female && self.collision_radius_female > 0.0 {
            (self.collision_radius_female, self.collision_height_female)
        } else {
            (self.collision_radius, self.collision_height)
        }
    }

    /// Level-1 max HP (used at creation).
    #[must_use]
    pub fn base_hp(&self) -> f64 {
        self.base_hp_max(1)
    }
    #[must_use]
    pub fn base_mp(&self) -> f64 {
        self.base_mp_max(1)
    }

    /// `getBaseHpMax(level)` — clamps out-of-range levels to the table ends.
    #[must_use]
    pub fn base_hp_max(&self, level: i32) -> f64 {
        table_get(&self.hp_table, level)
    }
    #[must_use]
    pub fn base_mp_max(&self, level: i32) -> f64 {
        table_get(&self.mp_table, level)
    }
    #[must_use]
    pub fn base_cp_max(&self, level: i32) -> f64 {
        table_get(&self.cp_table, level)
    }
    #[must_use]
    pub fn base_hp_regen(&self, level: i32) -> f64 {
        table_get(&self.hp_regen_table, level)
    }
    #[must_use]
    pub fn base_mp_regen(&self, level: i32) -> f64 {
        table_get(&self.mp_regen_table, level)
    }
    #[must_use]
    pub fn base_cp_regen(&self, level: i32) -> f64 {
        table_get(&self.cp_regen_table, level)
    }

    /// Java `getBaseDefBySlot(slotId)` — the naked defense of an *empty* slot,
    /// 0 when the slot has no base contribution (`_baseSlotDef`'s `getOrDefault`).
    #[must_use]
    pub fn base_def_by_slot(&self, slot: usize) -> i32 {
        self.base_def_by_slot.get(&slot).copied().unwrap_or(0)
    }
}

/// `<basePDef>`/`<baseMDef>` child tag → the slot its base defense belongs to
/// (Java's per-slot `_baseSlotDef` keys).
const DEF_SLOTS: [(&str, PaperdollSlot); 13] = [
    ("chest", PaperdollSlot::Chest),
    ("legs", PaperdollSlot::Legs),
    ("head", PaperdollSlot::Head),
    ("feet", PaperdollSlot::Feet),
    ("gloves", PaperdollSlot::Gloves),
    ("underwear", PaperdollSlot::Under),
    ("cloak", PaperdollSlot::Cloak),
    ("hair", PaperdollSlot::Hair),
    ("rear", PaperdollSlot::REar),
    ("lear", PaperdollSlot::LEar),
    ("rfinger", PaperdollSlot::RFinger),
    ("lfinger", PaperdollSlot::LFinger),
    ("neck", PaperdollSlot::Neck),
];

/// The index of [`DEF_SLOTS`]' slot; `None` for a tag with no paperdoll slot.
pub(crate) fn def_slot_index(tag: &str) -> Option<usize> {
    lookup(&DEF_SLOTS, tag).map(|slot| slot as usize)
}

fn table_get(table: &[f64], level: i32) -> f64 {
    if table.is_empty() {
        return 0.0;
    }
    let idx = level.max(1).to_usize().min(table.len() - 1);
    table[idx]
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct PlayerTemplateData {
    templates: FxHashMap<i32, PlayerTemplate>,
}

impl PlayerTemplateData {
    /// Every loaded class id.
    #[must_use]
    pub fn class_ids(&self) -> Vec<i32> {
        self.templates.keys().copied().collect()
    }

    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }
    /// The templates under this dist's shipped level cap.
    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(
            file_path,
            crate::experience::DIST_PLAYER_MAXIMUM_LEVEL.to_u8(),
        )
    }

    /// `max_level` is `ExperienceData.getMaxLevel()` (Java `MAX_LEVEL`).
    ///
    /// # Panics
    ///
    /// When the template directory cannot be read.
    pub fn load_from_with(file_path: &str, max_level: u8) -> Self {
        let mut templates = FxHashMap::default();
        // Deliberately **not** `xml::xml_files_in`: that helper answers an
        // unreadable directory with an empty list, and an empty player-template
        // set is not a degraded server, it is one where no character can be
        // created or loaded. The panic names the CWD because the usual cause is
        // a datapack path resolved from the wrong directory.
        let dir = format!("{file_path}{TEMPLATES_DIR}");
        if let Err(e) = std::fs::read_dir(&dir) {
            let cwd = std::env::current_dir().unwrap();
            panic!(
                "PlayerTemplateData: cannot read {TEMPLATES_DIR}: {e}, CWD: {}",
                cwd.display()
            )
        }
        for path in crate::xml::xml_files_under(&dir) {
            if let Some(t) = parse_template(&path, max_level as usize) {
                templates.insert(t.class_id, t);
            }
        }
        info!(
            "PlayerTemplateData: Loaded {} character templates.",
            templates.len()
        );
        Self { templates }
    }

    #[must_use]
    pub fn get(&self, class_id: i32) -> Option<&PlayerTemplate> {
        self.templates.get(&class_id)
    }

    /// The template every *stat* path wants: the active class's, falling back
    /// to the base class's. A subclass id that never got its own template file
    /// would otherwise recompute a player's stats off `PlayerTemplate::default`
    /// — zeroed base stats and collision box — the moment they switched to it.
    #[must_use]
    pub fn get_or_base(&self, class_id: i32, base_class_id: i32) -> Option<&PlayerTemplate> {
        self.get(class_id).or_else(|| self.get(base_class_id))
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            templates: FxHashMap::default(),
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn from_vec(templates: Vec<PlayerTemplate>) -> Self {
        Self {
            templates: templates.into_iter().map(|t| (t.class_id, t)).collect(),
        }
    }
}

fn parse_template(path: &std::path::Path, max_level: usize) -> Option<PlayerTemplate> {
    let content = std::fs::read_to_string(path).ok()?;
    parse_str(&content, max_level)
}

fn parse_str(content: &str, max_level: usize) -> Option<PlayerTemplate> {
    let mut reader = Reader::from_str(content);

    let mut t = PlayerTemplate {
        class_id: -1,
        base_p_skill_crit_rate: 5,
        base_safe_fall: 333,
        base_breath: 100,
        ..Default::default()
    };
    // Java `new double[ExperienceData.getMaxLevel()]`; index by level.
    t.hp_table = vec![0.0; max_level];
    t.mp_table = vec![0.0; max_level];
    t.cp_table = vec![0.0; max_level];
    t.hp_regen_table = vec![0.0; max_level];
    t.mp_regen_table = vec![0.0; max_level];
    t.cp_regen_table = vec![0.0; max_level];
    // The last `<level val>` read, for the missing-level extrapolation; and
    // whether a level past the cap ended the gain data (Java `return`s).
    let mut last_level: usize = 0;
    let mut gain_ended = false;

    let mut cur_tag = String::new();
    let mut in_creation_points = false;
    let mut cur_level: usize = 0; // 0 = not inside a <level>
    // Nested section we're inside, if any (for summed / grouped values).
    let mut section: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_owned();
                match name.as_str() {
                    "creationPoints" => in_creation_points = true,
                    "basePDef" | "baseMDef" | "baseMoveSpd" | "collisionMale"
                    | "collisionFemale" => section = Some(name.clone()),
                    "level" if !gain_ended => {
                        let level = crate::xml::attr_i32(&e, "val").unwrap_or(0);
                        match usize::try_from(level) {
                            Ok(level) if level <= max_level.saturating_sub(1) => {
                                cur_level = level;
                                last_level = level;
                            }
                            // `if (level > (maxLevel - 1)) return;` — the rest
                            // of the file, extrapolation included, is skipped.
                            // So it is after a negative level.
                            _ => {
                                gain_ended = true;
                                cur_level = 0;
                            }
                        }
                    }
                    _ => {}
                }
                cur_tag = name;
            }
            Ok(Event::Empty(e)) => {
                if in_creation_points && e.name().as_ref() == "node" {
                    let mut point = (0, 0, 0);
                    for a in e.attributes().flatten() {
                        let v = a.value.parse::<i32>().unwrap_or(0);
                        match a.key.as_ref() {
                            "x" => point.0 = v,
                            "y" => point.1 = v,
                            "z" => point.2 = v,
                            _ => {}
                        }
                    }
                    t.creation_points.push(point);
                }
            }
            Ok(Event::Text(txt)) => {
                let text = txt.into_inner();
                let text = text.trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let int = || text.parse::<i32>().unwrap_or(0);
                let flt = || text.parse::<f64>().unwrap_or(0.0);
                // Per-level HP/MP/CP tables.
                if cur_level > 0 && cur_level < t.hp_table.len() {
                    match cur_tag.as_str() {
                        "hp" => t.hp_table[cur_level] = as_float(flt()),
                        "mp" => t.mp_table[cur_level] = as_float(flt()),
                        "cp" => t.cp_table[cur_level] = as_float(flt()),
                        "hpRegen" => t.hp_regen_table[cur_level] = flt(),
                        "mpRegen" => t.mp_regen_table[cur_level] = flt(),
                        "cpRegen" => t.cp_regen_table[cur_level] = flt(),
                        _ => {}
                    }
                    continue;
                }
                // Summed / grouped sections.
                match section.as_deref() {
                    Some("basePDef") => {
                        t.base_p_def += int();
                        if let Some(slot) = def_slot_index(&cur_tag) {
                            t.base_def_by_slot.insert(slot, int());
                        }
                        continue;
                    }
                    Some("baseMDef") => {
                        t.base_m_def += int();
                        if let Some(slot) = def_slot_index(&cur_tag) {
                            t.base_def_by_slot.insert(slot, int());
                        }
                        continue;
                    }
                    Some("baseMoveSpd") => {
                        match cur_tag.as_str() {
                            "walk" => t.base_walk_spd = int(),
                            "run" => t.base_run_spd = int(),
                            "slowSwim" => t.base_swim_walk_spd = int(),
                            "fastSwim" => t.base_swim_run_spd = int(),
                            _ => {}
                        }
                        continue;
                    }
                    Some("collisionMale") => {
                        match cur_tag.as_str() {
                            "radius" => t.collision_radius = flt(),
                            "height" => t.collision_height = flt(),
                            _ => {}
                        }
                        continue;
                    }
                    Some("collisionFemale") => {
                        match cur_tag.as_str() {
                            "radius" => t.collision_radius_female = flt(),
                            "height" => t.collision_height_female = flt(),
                            _ => {}
                        }
                        continue;
                    }
                    _ => {}
                }
                match cur_tag.as_str() {
                    "classId" => t.class_id = int(),
                    "baseSTR" => t.base_str = int(),
                    "baseDEX" => t.base_dex = int(),
                    "baseCON" => t.base_con = int(),
                    "baseINT" => t.base_int = int(),
                    "baseWIT" => t.base_wit = int(),
                    "baseMEN" => t.base_men = int(),
                    "baseLUC" => t.base_luc = int(),
                    "baseCHA" => t.base_cha = int(),
                    "basePAtk" => t.base_p_atk = int(),
                    "basePAtkSpd" => t.base_p_atk_spd = int(),
                    "baseMAtk" => t.base_m_atk = int(),
                    "baseMAtkSpd" => t.base_m_atk_spd = int(),
                    "baseCritRate" => t.base_crit_rate = int(),
                    "baseMCritRate" => t.base_m_crit_rate = int(),
                    "basePSkillCritRate" => t.base_p_skill_crit_rate = int(),
                    "baseAtkRange" => t.base_atk_range = int(),
                    "baseSafeFall" => t.base_safe_fall = int(),
                    "baseBreath" => t.base_breath = int(),
                    _ => {}
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                "creationPoints" => in_creation_points = false,
                "level" => cur_level = 0,
                "basePDef" | "baseMDef" | "baseMoveSpd" | "collisionMale" | "collisionFemale" => {
                    section = None;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => return None,
            _ => {}
        }
    }

    if t.class_id < 0 {
        return None;
    }
    if !gain_ended {
        generate_missing_levels(&mut t, last_level, max_level);
    }
    Some(t)
}

/// Java keeps the max HP/MP/CP tables as `float[]` (`_baseHp[level] = (float)
/// value`), the regen tables as `double[]`; every value read back is the
/// float's.
fn as_float(v: f64) -> f64 {
    f64::from(v.to_f32())
}

/// Java's "Generate missing stats automatically" loop, run when a template's
/// `lvlUpgainData` stops short of `maxLevel - 1`.
fn generate_missing_levels(t: &mut PlayerTemplate, mut level: usize, max_level: usize) {
    while level >= 2 && level + 1 < max_level {
        level += 1;
        let l = level.to_f64();
        let grow = |m1: f64| f64::midpoint((m1 * l) / (l - 1.0), (m1 * (l + 1.0)) / (l - 1.0));
        t.hp_table[level] = as_float(grow(t.hp_table[level - 1]));
        t.mp_table[level] = as_float(grow(t.mp_table[level - 1]));
        t.cp_table[level] = as_float(grow(t.cp_table[level - 1]));
        t.hp_regen_table[level] = t.hp_regen_table[level - 1] * 2.0 - t.hp_regen_table[level - 2];
        t.mp_regen_table[level] = t.mp_regen_table[level - 1] * 2.0 - t.mp_regen_table[level - 2];
        t.cp_regen_table[level] = t.cp_regen_table[level - 1] * 2.0 - t.cp_regen_table[level - 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::inventory::PaperdollSlot;

    /// A template of class 7 for levels 1 to 5 (`MAX_LEVEL` 6).
    fn template(body: &str) -> PlayerTemplate {
        parse_str(&format!("<list><classId>7</classId>{body}</list>"), 6).expect("parses")
    }

    /// The values a template declares are read; the ones it does not keep
    /// Java's defaults.
    #[test]
    fn safe_fall_and_breath_come_from_each_template() {
        let declared = template(
            "<staticData><baseSafeFall>250</baseSafeFall><baseBreath>150</baseBreath>\
             <basePSkillCritRate>9</basePSkillCritRate></staticData>",
        );
        assert_eq!((declared.base_safe_fall, declared.base_breath), (250, 150));
        assert_eq!(declared.base_p_skill_crit_rate, 9);

        let bare = template("");
        assert_eq!((bare.base_safe_fall, bare.base_breath), (333, 100));
        assert_eq!(bare.base_p_skill_crit_rate, 5);
        assert!(parse_str("<list></list>", 6).is_none(), "no class id");
    }

    /// Each sex has its own collision box; a template without a female one
    /// uses the male one for both.
    #[test]
    fn the_female_collision_box_falls_back_to_the_male_one() {
        let male = "<collisionMale><radius>9</radius><height>23.5</height></collisionMale>";
        let female = "<collisionFemale><radius>7.5</radius><height>22.8</height></collisionFemale>";
        let both = template(&format!("{male}{female}"));
        assert_eq!(both.collision(false), (9.0, 23.5));
        assert_eq!(both.collision(true), (7.5, 22.8));
        assert_eq!(template(male).collision(true), (9.0, 23.5));
    }

    /// The naked defence is the sum of the slots, and each slot keeps its own
    /// share for the worn piece to replace.
    #[test]
    fn slot_defences_are_summed_and_kept_by_slot() {
        let t = template(
            "<basePDef><chest>31</chest><legs>18</legs></basePDef>\
             <baseMDef><neck>13</neck></baseMDef>",
        );
        assert_eq!((t.base_p_def, t.base_m_def), (49, 13));
        assert_eq!(t.base_def_by_slot(PaperdollSlot::Chest as usize), 31);
        assert_eq!(t.base_def_by_slot(PaperdollSlot::Neck as usize), 13);
        assert_eq!(t.base_def_by_slot(PaperdollSlot::Head as usize), 0);
    }

    /// Java's "Generate missing stats automatically": HP/MP/CP grow by
    /// `m * (2l + 1) / (2(l - 1))`, the regens by their last step. A row past
    /// the cap ends the gain data instead, and nothing is generated.
    #[test]
    fn levels_missing_below_the_cap_are_generated() {
        let rows = "<level val=\"1\"><hp>10</hp><hpRegen>1</hpRegen></level>\
                    <level val=\"2\"><hp>20</hp><hpRegen>1.5</hpRegen></level>";
        let short = template(&format!("<lvlUpgainData>{rows}</lvlUpgainData>"));
        let hp: Vec<f64> = (0..=6).map(|l| short.base_hp_max(l)).collect();
        assert_eq!(
            hp,
            [10.0, 10.0, 20.0, 35.0, 52.5, 72.1875, 72.1875],
            "clamped to levels 1 and 5"
        );
        assert_eq!(short.base_hp_regen(5), 3.0);

        let long = template(&format!(
            "<lvlUpgainData>{rows}<level val=\"6\"><hp>99</hp></level>\
             <level val=\"3\"><hp>30</hp></level></lvlUpgainData>"
        ));
        assert_eq!(long.base_hp_max(2), 20.0);
        assert_eq!(long.base_hp_max(3), 0.0, "after the row past the cap");
        assert_eq!(long.base_hp_max(5), 0.0);
    }
}
