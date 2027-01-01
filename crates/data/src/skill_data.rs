use std::cell::RefCell;

use commons::util::lookup;
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::BuildHasher;
use std::str::FromStr;

use tracing::info;

use crate::model::skill::Skill;
use crate::model::skill::effects::RestorationGroup;

mod build;
mod conditions;
mod finalize;
pub(crate) mod parse;
mod registry;

use crate::xml::attr_i32;
use parse::parse_str;

pub const SKILLS_DIR: &str = "data/stats/skills";

pub(crate) const FEAR_TICKS: i32 = 5;

#[must_use]
pub fn option_effects<S: BuildHasher>(
    name: &str,
    params: &HashMap<String, String, S>,
) -> Vec<crate::model::skill::effects::SkillEffect> {
    let effect = ParsedEffect {
        scope: EffectScope::General,
        name: name.to_string(),
        params: params
            .iter()
            .map(|(k, v)| (k.clone(), FxHashMap::from_iter([(0, v.clone())])))
            .collect(),
        sub_params: FxHashMap::default(),
        mode: params
            .get("mode")
            .cloned()
            .unwrap_or_else(|| "DIFF".to_string()),
        groups: Vec::new(),
        armor_condition: 0,
        weapon_condition: 0,
        from_level: None,
        to_level: None,
        from_sub_level: None,
        to_sub_level: None,
    };
    build::effect::of(&effect, 1, 0, &RefCell::new(SkillGaps::default()))
}

/// XML name -> ids of the skills that declared something the parser does not
/// act on.
pub type GapMap = BTreeMap<String, BTreeSet<i32>>;

/// What the parser dropped while loading. The parser is fail-open, so a name
/// missing here does not prove the skill works.
#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SkillGaps {
    pub effects: GapMap,
    /// Keyed `"<block>/<effect name>"`.
    pub effect_scopes: GapMap,
    /// Keyed `"<block>/<name>"`.
    pub conditions: GapMap,
    pub target_types: GapMap,
    pub affect_scopes: GapMap,
    pub affect_objects: GapMap,
    pub operate_types: GapMap,
}

/// Learnable skills whose unhandled effect or condition is deliberate, with the
/// reason. They log at `info`, and the coverage census fails on a stale entry.
pub const RECORDED_OUT_OF_SCOPE: &[(i32, &str)] = &[];

#[must_use]
pub fn recorded_reason(id: i32) -> Option<&'static str> {
    lookup(RECORDED_OUT_OF_SCOPE, id)
}

/// True only when every learnable skill with this gap is on
/// [`RECORDED_OUT_OF_SCOPE`].
#[must_use]
pub fn is_recorded_decision(ids: &BTreeSet<i32>, learnable: &BTreeSet<i32>) -> bool {
    ids.iter()
        .filter(|id| learnable.contains(id))
        .all(|id| recorded_reason(*id).is_some())
}

impl SkillGaps {
    fn record(map: &mut GapMap, name: &str, skill_id: i32) {
        if let Some(ids) = map.get_mut(name) {
            ids.insert(skill_id);
        } else {
            map.insert(name.to_owned(), BTreeSet::from([skill_id]));
        }
    }

    #[must_use]
    pub fn categories(&self) -> [(&'static str, &GapMap); 7] {
        [
            ("effect", &self.effects),
            ("effect-scope", &self.effect_scopes),
            ("condition", &self.conditions),
            ("targetType", &self.target_types),
            ("affectScope", &self.affect_scopes),
            ("affectObject", &self.affect_objects),
            ("operateType", &self.operate_types),
        ]
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SkillData {
    skills: FxHashMap<(i32, i32), Skill>,
    /// Keyed `(id, level, sub_level)`.
    enchanted: FxHashMap<(i32, i32, i32), Skill>,
    /// `(id, level)` -> the sub-level ranges it can enchant into; non-empty
    /// means enchantable.
    routes: FxHashMap<(i32, i32), Vec<(i32, i32)>>,
    names: FxHashMap<i32, String>,
    max_levels: FxHashMap<i32, i32>,
    gaps: SkillGaps,
}

#[derive(Default)]
pub(crate) struct ParsedSkills {
    pub(crate) skills: FxHashMap<(i32, i32), Skill>,
    pub(crate) enchanted: FxHashMap<(i32, i32, i32), Skill>,
    pub(crate) routes: FxHashMap<(i32, i32), Vec<(i32, i32)>>,
    pub(crate) names: FxHashMap<i32, String>,
    pub(crate) max_levels: FxHashMap<i32, i32>,
    pub(crate) gaps: RefCell<SkillGaps>,
}

impl SkillData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, true)
    }

    pub fn load_from_with(file_path: &str, custom: bool) -> Self {
        let mut out = ParsedSkills::default();
        let mut dirs = vec![format!("{file_path}{SKILLS_DIR}")];
        if custom {
            dirs.push(format!("{file_path}{SKILLS_DIR}/custom"));
        }
        // `xml_files_in` sorts, so a duplicate id has the same winner on every
        // run.
        for d in dirs {
            for path in crate::xml::xml_files_in(&d) {
                parse_file(&path, &mut out);
            }
        }
        info!(
            "SkillData: Loaded {} skill levels (+{} enchanted variants, {} enchantable).",
            out.skills.len(),
            out.enchanted.len(),
            out.routes.len()
        );
        // The gap report is logged later by `GameData::load`: it needs the
        // skill trees, which are not parsed yet.
        Self::from_parsed(out)
    }

    pub(crate) fn from_parsed(out: ParsedSkills) -> Self {
        Self {
            skills: out.skills,
            enchanted: out.enchanted,
            routes: out.routes,
            names: out.names,
            max_levels: out.max_levels,
            gaps: out.gaps.into_inner(),
        }
    }

    pub fn name(&self, id: i32) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    #[must_use]
    pub fn gaps(&self) -> &SkillGaps {
        &self.gaps
    }

    /// A level above the highest one built answers with the plain skill at the
    /// highest level; some item and NPC templates rely on it.
    #[must_use]
    pub fn get(&self, id: i32, level: i32) -> Option<&Skill> {
        self.skills
            .get(&(id, level))
            .or_else(|| self.over_max_level(id, level))
    }

    /// `sub <= 0` is the plain skill.
    #[must_use]
    pub fn get_enchanted(&self, id: i32, level: i32, sub: i32) -> Option<&Skill> {
        if sub <= 0 {
            self.get(id, level)
        } else {
            self.enchanted
                .get(&(id, level, sub))
                .or_else(|| self.over_max_level(id, level))
        }
    }

    fn over_max_level(&self, id: i32, level: i32) -> Option<&Skill> {
        let max = self.max_level(id);
        (max > 0 && level > max)
            .then(|| self.skills.get(&(id, max)))
            .flatten()
    }

    /// `(first, last)` sub-level bounds; empty when the skill cannot be
    /// enchanted.
    pub fn enchant_routes(&self, id: i32, level: i32) -> &[(i32, i32)] {
        self.routes.get(&(id, level)).map_or(&[], Vec::as_slice)
    }

    /// 0 for an unknown id.
    #[must_use]
    pub fn max_level(&self, id: i32) -> i32 {
        self.max_levels.get(&id).copied().unwrap_or(0)
    }

    /// Overrides `abnormal_time` from the config list: added to it for levels
    /// 100 to 140, replacing it otherwise; `T` skills are exempt. Apply once at
    /// boot, before anything reads the time.
    pub fn apply_skill_duration_list(&mut self, list: &FxHashMap<i32, i32>) {
        if list.is_empty() {
            return;
        }
        for skill in self.skills.values_mut().chain(self.enchanted.values_mut()) {
            if skill.operate_code == "T" {
                continue;
            }
            if let Some(&secs) = list.get(&skill.id) {
                if skill.level < 100 || skill.level > 140 {
                    skill.abnormal_time = secs;
                } else {
                    skill.abnormal_time += secs;
                }
            }
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            skills: FxHashMap::default(),
            enchanted: FxHashMap::default(),
            routes: FxHashMap::default(),
            names: FxHashMap::default(),
            max_levels: FxHashMap::default(),
            gaps: SkillGaps::default(),
        }
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, skill: Skill) {
        self.note_level_for_test(skill.id, skill.level);
        self.skills.insert((skill.id, skill.level), skill);
    }

    #[doc(hidden)]
    pub fn insert_name_for_test(&mut self, id: i32, name: &str) {
        self.names.insert(id, name.to_string());
    }

    #[doc(hidden)]
    pub fn insert_enchanted_for_test(&mut self, skill: Skill) {
        self.note_level_for_test(skill.id, skill.level);
        self.enchanted
            .insert((skill.id, skill.level, skill.sub_level), skill);
    }

    fn note_level_for_test(&mut self, id: i32, level: i32) {
        let max = self.max_levels.entry(id).or_insert(level);
        *max = (*max).max(level);
    }

    #[doc(hidden)]
    pub fn insert_route_for_test(&mut self, id: i32, level: i32, range: (i32, i32)) {
        self.routes.entry((id, level)).or_default().push(range);
    }
}

/// `a,b`
pub(crate) fn int_pair(text: &str) -> Option<(i32, i32)> {
    let (first, second) = text.split_once(',')?;
    Some((first.trim().parse().ok()?, second.trim().parse().ok()?))
}

/// Level 0 holds a bare scalar, which applies to every level.
pub(crate) type LeveledValues = FxHashMap<String, FxHashMap<i32, String>>;

pub(crate) fn value_at<'a>(values: &'a LeveledValues, field: &str, level: i32) -> Option<&'a str> {
    let table = values.get(field)?;
    table
        .get(&level)
        .or_else(|| table.get(&0))
        .map(String::as_str)
}

pub(crate) fn parsed_at<T: FromStr>(values: &LeveledValues, field: &str, level: i32) -> Option<T> {
    value_at(values, field, level)?.parse().ok()
}

/// The effect's own `magicType` param (the MP cost and reuse rate bucket), not
/// the skill's `isMagic`.
pub(crate) fn effect_magic_type(values: &LeveledValues, level: i32) -> i32 {
    parsed_at(values, "magicType", level).unwrap_or(0)
}

fn parse_file(path: &std::path::Path, out: &mut ParsedSkills) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    parse_str(&content, out);
}

/// `level` is the default for both `fromLevel` and `toLevel`, and `subLevel`
/// for both sub-level bounds.
pub(crate) fn effect_level_attrs(
    e: &quick_xml::events::BytesStart,
) -> (Option<i32>, Option<i32>, Option<i32>, Option<i32>) {
    let level = attr_i32(e, "level");
    let sub_level = attr_i32(e, "subLevel");
    (
        attr_i32(e, "fromLevel").or(level),
        attr_i32(e, "toLevel").or(level),
        attr_i32(e, "fromSubLevel").or(sub_level),
        attr_i32(e, "toSubLevel").or(sub_level),
    )
}

#[derive(Debug, Clone)]
pub(crate) struct RangedRow {
    from_level: i32,
    to_level: i32,
    /// 0 for a plain per-level row, 1001 or more for an enchant-route row.
    from_sub: i32,
    to_sub: i32,
    text: String,
}

/// `None` for a plain row; `fromLevel` defaults to 1 and `toLevel` to all
/// levels.
pub(crate) fn ranged_bounds(e: &quick_xml::events::BytesStart) -> Option<RangedRow> {
    let from_level = attr_i32(e, "fromLevel");
    let from_sub = attr_i32(e, "fromSubLevel");
    if from_level.is_none() && from_sub.is_none() {
        return None;
    }
    Some(RangedRow {
        from_level: from_level.unwrap_or(1),
        to_level: attr_i32(e, "toLevel").unwrap_or(i32::MAX),
        from_sub: from_sub.unwrap_or(0),
        to_sub: attr_i32(e, "toSubLevel").or(from_sub).unwrap_or(0),
        text: String::new(),
    })
}

/// Call only when `build_condition` returned `None`: the condition will not be
/// enforced.
pub(crate) fn record_unported_condition(gaps: &mut SkillGaps, c: &ParsedCondition, skill_id: i32) {
    SkillGaps::record(
        &mut gaps.conditions,
        &format!("{}/{}", c.scope.into_str(), c.name),
        skill_id,
    );
}

pub(crate) fn record_dropped_scope(
    gaps: &mut SkillGaps,
    block: &str,
    name: Option<&str>,
    skill_id: i32,
) {
    let Some(name) = name else { return };
    SkillGaps::record(
        &mut gaps.effect_scopes,
        &format!("{block}/{name}"),
        skill_id,
    );
}

/// `END` effects run when the buff comes off, `START` when a cast begins,
/// `CHANNELING` on each channeling tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString)]
pub(crate) enum EffectScope {
    #[strum(serialize = "effects")]
    General,
    #[strum(serialize = "selfEffects")]
    SelfScope,
    #[strum(serialize = "pveEffects")]
    Pve,
    #[strum(serialize = "pvpEffects")]
    Pvp,
    #[strum(serialize = "channelingEffects")]
    Channeling,
    #[strum(serialize = "startEffects")]
    Start,
    #[strum(serialize = "endEffects")]
    End,
    #[strum(disabled)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(const_into_str)]
pub(crate) enum CondScope {
    #[strum(serialize = "conditions")]
    General,
    #[strum(serialize = "targetConditions")]
    Target,
    #[strum(serialize = "passiveConditions")]
    Passive,
}

#[derive(Clone)]
pub(crate) struct ParsedCondition {
    scope: CondScope,
    name: String,
    params: LeveledValues,
    sub_params: FxHashMap<String, Vec<RangedRow>>,
    lists: FxHashMap<String, Vec<String>>,
}

#[derive(Clone)]
pub(crate) struct ParsedEffect {
    scope: EffectScope,
    name: String,
    params: LeveledValues,
    sub_params: FxHashMap<String, Vec<RangedRow>>,
    mode: String,
    groups: Vec<RestorationGroup>,
    armor_condition: u8,
    weapon_condition: u32,
    from_level: Option<i32>,
    to_level: Option<i32>,
    /// Sub-levels are enchant routes (1001+, 2001+): an effect that names them
    /// belongs to the enchanted instances only.
    from_sub_level: Option<i32>,
    to_sub_level: Option<i32>,
}

impl ParsedEffect {
    /// No level attributes means every level, a range with only one bound
    /// matches nothing, and a param row keyed exactly `(level, sub)` applies
    /// the effect whatever its range says. `sub` is 0 for the unenchanted
    /// skill.
    fn applies_at(&self, level: i32, sub: i32) -> bool {
        let in_range = |bounds: (Option<i32>, Option<i32>), at: i32| match bounds {
            (None, None) => true,
            (Some(from), Some(to)) => from <= at && at <= to,
            _ => false,
        };
        self.keys_exactly(level, sub)
            || (in_range((self.from_level, self.to_level), level)
                && in_range((self.from_sub_level, self.to_sub_level), sub))
    }

    fn keys_exactly(&self, level: i32, sub: i32) -> bool {
        sub > 0
            && self.sub_params.values().flatten().any(|r| {
                r.from_sub > 0
                    && (r.from_level..=r.to_level).contains(&level)
                    && (r.from_sub..=r.to_sub).contains(&sub)
            })
    }

    /// True for a per-level or ranged param row covering `level`; scalar params
    /// never count.
    fn keys_level(&self, level: i32) -> bool {
        (level != 0 && self.params.values().any(|table| table.contains_key(&level)))
            || self
                .sub_params
                .values()
                .flatten()
                .any(|r| r.from_level <= level && level <= r.to_level)
    }
}

#[cfg(test)]
mod tests;
