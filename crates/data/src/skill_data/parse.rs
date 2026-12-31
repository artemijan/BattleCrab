use super::CondScope;
use super::EffectScope;
use super::LeveledValues;
use super::ParsedCondition;
use super::ParsedEffect;
use super::ParsedSkills;
use super::RangedRow;
use super::SkillGaps;
use super::effect_level_attrs;
use super::finalize::finalize_skill;
use super::is_recorded_decision;
use super::ranged_bounds;
use super::record_dropped_scope;
use super::recorded_reason;
use crate::item_data::kinds::{ArmorType, WeaponType};
use crate::model::skill::effects::RestorationGroup;
use crate::model::skill::effects::RestorationItem;
use crate::xml;
use crate::xml::attr_f64;
use crate::xml::attr_i32;
use crate::xml::attr_i64;
use crate::xml::attr_str;
use quick_xml::events::BytesStart;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use tracing::info;
use tracing::warn;

pub(crate) fn parse_str(content: &str, out: &mut ParsedSkills) {
    let mut p = SkillParser::new();
    for event in xml::events(content) {
        match event {
            Event::Empty(e) => p.on_empty(&e, out),
            Event::Start(e) => p.on_start(&e, out),
            Event::Text(raw) => {
                let text = raw.into_inner();
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                p.on_text(text);
            }
            Event::End(_) => p.on_end(out),
            _ => {}
        }
    }
}

struct SkillParser {
    skill_id: i32,
    skill_name: String,
    display_id: Option<i32>,
    level_range: (i32, i32),
    values: LeveledValues,
    cur_field: String,
    pending_level: i32,

    effects: Vec<ParsedEffect>,
    cur_effect_levels: (Option<i32>, Option<i32>, Option<i32>, Option<i32>),
    in_effects: bool,
    cur_scope: EffectScope,
    cond_block: Option<String>,
    conditions: Vec<ParsedCondition>,
    cur_cond_params: LeveledValues,
    cur_cond_sub_params: FxHashMap<String, Vec<RangedRow>>,
    cur_cond_lists: FxHashMap<String, Vec<String>>,
    cur_cond_name: Option<String>,
    cur_cond_field: String,
    pending_range: Option<RangedRow>,
    field_rows: FxHashMap<String, Vec<RangedRow>>,
    cur_effect_sub_params: FxHashMap<String, Vec<RangedRow>>,
    cur_effect_name: Option<String>,
    cur_effect_params: LeveledValues,
    cur_effect_mode: String,
    cur_effect_field: String,
    /// 0 = no armor condition.
    cur_effect_armor: u8,
    /// 0 = no weapon condition.
    cur_effect_weapon: u32,

    cur_restoration_groups: Vec<RestorationGroup>,
    cur_group_chance: f64,
    cur_group_items: Vec<RestorationItem>,

    path: Vec<String>,
}

impl SkillParser {
    fn new() -> Self {
        Self {
            skill_id: -1,
            skill_name: String::new(),
            display_id: None,
            level_range: (1, 0),
            values: FxHashMap::default(),
            cur_field: String::new(),
            pending_level: 0,
            effects: Vec::new(),
            cur_effect_levels: (None, None, None, None),
            in_effects: false,
            cur_scope: EffectScope::General,
            cond_block: None,
            conditions: Vec::new(),
            cur_cond_params: FxHashMap::default(),
            cur_cond_sub_params: FxHashMap::default(),
            cur_cond_lists: FxHashMap::default(),
            cur_cond_name: None,
            cur_cond_field: String::new(),
            pending_range: None,
            field_rows: FxHashMap::default(),
            cur_effect_sub_params: FxHashMap::default(),
            cur_effect_name: None,
            cur_effect_params: FxHashMap::default(),
            cur_effect_mode: String::from("DIFF"),
            cur_effect_field: String::new(),
            cur_effect_armor: 0,
            cur_effect_weapon: 0,
            cur_restoration_groups: Vec::new(),
            cur_group_chance: 0.0,
            cur_group_items: Vec::new(),
            path: Vec::new(),
        }
    }

    fn on_empty(&mut self, e: &BytesStart<'_>, out: &mut ParsedSkills) {
        // An `Empty` element fires no Start/End pair, so coverage has to be
        // recorded here too.
        if self.path.len() == 2
            && e.name().as_ref() == "condition"
            && let Some(block) = &self.cond_block
        {
            // A param-less condition must be pushed here or it is lost: `Empty`
            // fires no Start/End pair.
            if let (Some(scope), Some(name)) =
                (block.parse::<CondScope>().ok(), attr_str(e, "name"))
            {
                self.conditions.push(ParsedCondition {
                    scope,
                    name,
                    params: FxHashMap::default(),
                    sub_params: FxHashMap::default(),
                    lists: FxHashMap::default(),
                });
            }
        }
        // Not pushed onto `path`: no `End` event follows.
        if self.in_effects
            && self.cur_effect_field == "items"
            && self.path.len() == 5
            && e.name().as_ref() == "item"
        {
            if let (Some(item_id), Some(count)) = (attr_i32(e, "id"), attr_i64(e, "count")) {
                self.cur_group_items.push(RestorationItem {
                    item_id,
                    count,
                    min_enchant: attr_i32(e, "minEnchant").unwrap_or(0),
                    max_enchant: attr_i32(e, "maxEnchant").unwrap_or(0),
                });
            }
        } else if self.in_effects
            && self.cur_effect_field == "templates"
            && self.path.len() == 4
            && e.name().as_ref() == "item"
        {
            // Kept as a scalar `templates` param: `id,min,max` rows joined by
            // `;`.
            if let (Some(id), Some(min), Some(max)) = (
                attr_i32(e, "templateId"),
                attr_i32(e, "minChance"),
                attr_i32(e, "maxChance"),
            ) {
                let row = format!("{id},{min},{max}");
                let joined = self
                    .cur_effect_params
                    .entry("templates".to_string())
                    .or_default()
                    .entry(0)
                    .or_default();
                if !joined.is_empty() {
                    joined.push(';');
                }
                joined.push_str(&row);
            }
        } else if self.in_effects && self.path.len() == 2 && e.name().as_ref() == "effect" {
            // A self-closing effect must be captured here or it is silently
            // dropped.
            if let Some(effect_name) = attr_str(e, "name") {
                if self.cur_scope == EffectScope::Other {
                    record_dropped_scope(
                        &mut out.gaps.borrow_mut(),
                        &self.cur_field,
                        Some(&effect_name),
                        self.skill_id,
                    );
                }
                let (from_level, to_level, from_sub_level, to_sub_level) = effect_level_attrs(e);
                self.effects.push(ParsedEffect {
                    scope: self.cur_scope,
                    name: effect_name,
                    params: FxHashMap::default(),
                    sub_params: FxHashMap::default(),
                    mode: String::from("DIFF"),
                    groups: Vec::new(),
                    armor_condition: 0,
                    weapon_condition: 0,
                    from_level,
                    to_level,
                    from_sub_level,
                    to_sub_level,
                });
            }
        }
    }

    fn on_start(&mut self, e: &BytesStart<'_>, out: &mut ParsedSkills) {
        let name = e.name().as_ref().to_owned();

        // Must stay ahead of the branch chain, which only descends into the
        // general condition block.

        if self.path.is_empty() {
            if name != "skill" {
                return;
            }
            self.skill_id = attr_i32(e, "id").unwrap_or(-1);
            self.skill_name = attr_str(e, "name").unwrap_or_default();
            self.display_id = attr_i32(e, "displayId");
            self.level_range = (
                attr_i32(e, "fromLevel").unwrap_or(1),
                attr_i32(e, "toLevel").unwrap_or(0),
            );
            self.values.clear();
            self.effects.clear();
            self.conditions.clear();
            self.cond_block = None;
            self.in_effects = false;
            self.field_rows.clear();
            self.pending_range = None;
        } else if self.path.len() == 1 {
            self.cur_field.clone_from(&name);
            if name.ends_with("ffects") {
                self.in_effects = true;
                self.cur_scope = name.parse().unwrap_or(EffectScope::Other);
            } else if name.ends_with("onditions") {
                // Legacy `<conditions msgId addName>` blocks share this name;
                // only `<condition>` children are read.
                self.cond_block = Some(name.clone());
            }
        } else if self.path.len() == 2
            && name == "value"
            && !self.in_effects
            && self.cond_block.is_none()
        {
            self.pending_level = attr_i32(e, "level").unwrap_or(0);
            self.pending_range = ranged_bounds(e);
        } else if self.path.len() == 2 && self.cond_block.is_some() && name == "condition" {
            self.cur_cond_name = attr_str(e, "name");
        } else if self.path.len() == 4 && self.cond_block.is_some() && name == "value" {
            self.pending_level = attr_i32(e, "level").unwrap_or(0);
            self.pending_range = ranged_bounds(e);
        } else if self.path.len() == 3 && self.cond_block.is_some() {
            self.cur_cond_field.clone_from(&name);
        } else if self.path.len() == 2 && self.in_effects && name == "effect" {
            if self.cur_scope == EffectScope::Other {
                record_dropped_scope(
                    &mut out.gaps.borrow_mut(),
                    &self.cur_field,
                    attr_str(e, "name").as_deref(),
                    self.skill_id,
                );
            }
            self.cur_effect_name = attr_str(e, "name");
            self.cur_effect_levels = effect_level_attrs(e);
            self.cur_effect_params = FxHashMap::default();
            self.cur_effect_mode = String::from("DIFF");
            self.cur_effect_armor = 0;
            self.cur_effect_weapon = 0;
            self.cur_restoration_groups = Vec::new();
            self.cur_effect_sub_params = FxHashMap::default();
        } else if self.path.len() == 3 && self.in_effects {
            self.cur_effect_field.clone_from(&name);
        } else if self.path.len() == 4 && self.in_effects && name == "value" {
            self.pending_level = attr_i32(e, "level").unwrap_or(0);
            self.pending_range = ranged_bounds(e);
        } else if self.path.len() == 4
            && self.in_effects
            && self.cur_effect_field == "items"
            && name == "item"
        {
            self.cur_group_chance = attr_f64(e, "chance").unwrap_or(0.0);
            self.cur_group_items = Vec::new();
        }
        self.path.push(name);
    }

    fn on_text(&mut self, text: &str) {
        if self.cond_block.is_some() {
            match self.path.len() {
                4 => {
                    self.cur_cond_params
                        .entry(self.cur_cond_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                5 if self.path.last().is_some_and(|t| t == "item") => {
                    self.cur_cond_lists
                        .entry(self.cur_cond_field.clone())
                        .or_default()
                        .push(text.to_string());
                }
                5 if self.pending_range.is_some() => {
                    let mut row = self.pending_range.take().expect("checked");
                    row.text = text.to_string();
                    self.cur_cond_sub_params
                        .entry(self.cur_cond_field.clone())
                        .or_default()
                        .push(row);
                }
                5 => {
                    self.cur_cond_params
                        .entry(self.cur_cond_field.clone())
                        .or_default()
                        .insert(self.pending_level, text.to_string());
                }
                _ => {}
            }
        } else if self.in_effects && self.cur_effect_field == "armorType" && self.path.len() == 5 {
            self.cur_effect_armor |= text.parse::<ArmorType>().unwrap_or_default().mask_bit();
        } else if self.in_effects && self.cur_effect_field == "weaponType" && self.path.len() == 5 {
            self.cur_effect_weapon |= text.parse::<WeaponType>().unwrap_or_default().mask_bit();
        } else if self.in_effects {
            match self.path.len() {
                // Kept in the params too: handlers that default an absent
                // `<mode>` to something other than `DIFF` read it there.
                4 if self.cur_effect_field == "mode" => {
                    self.cur_effect_mode = text.to_string();
                    self.cur_effect_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                4 => {
                    self.cur_effect_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                5 if self.cur_effect_field == "items"
                    && matches!(
                        self.path.last().map(String::as_str),
                        Some("itemId" | "itemCount" | "itemEnchantmentLevel")
                    ) =>
                {
                    self.cur_effect_params
                        .entry(self.path.last().cloned().unwrap_or_default())
                        .or_default()
                        .insert(0, text.to_string());
                }
                5 if self.pending_range.is_some() => {
                    let mut row = self.pending_range.take().expect("checked");
                    row.text = text.to_string();
                    self.cur_effect_sub_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .push(row);
                }
                5 => {
                    self.cur_effect_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .insert(self.pending_level, text.to_string());
                }
                _ => {}
            }
        } else {
            match self.path.len() {
                2 => {
                    self.values
                        .entry(self.cur_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                // Must stay ahead of the level-0 arm, or a ranged row's `{…}`
                // text overwrites the scalar fallback.
                3 if self.pending_range.is_some() => {
                    let mut row = self.pending_range.take().expect("checked");
                    row.text = text.to_string();
                    self.field_rows
                        .entry(self.cur_field.clone())
                        .or_default()
                        .push(row);
                }
                3 => {
                    self.values
                        .entry(self.cur_field.clone())
                        .or_default()
                        .insert(self.pending_level, text.to_string());
                }
                // Kept as one scalar: `required,skill` pairs joined by `;`.
                4 if self.cur_field == "attachSkillList" => {
                    let joined = self
                        .values
                        .entry(self.cur_field.clone())
                        .or_default()
                        .entry(0)
                        .or_default();
                    match self.path.last().map(String::as_str) {
                        Some("requiredSkillId") => {
                            if !joined.is_empty() {
                                joined.push(';');
                            }
                            joined.push_str(text);
                            joined.push(',');
                        }
                        Some("skillId") => joined.push_str(text),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn on_end(&mut self, out: &mut ParsedSkills) {
        let closed = self.path.pop().unwrap_or_default();
        if closed == "skill" {
            finalize_skill(
                self.skill_id,
                &self.skill_name,
                self.display_id,
                self.level_range,
                &self.values,
                &self.effects,
                &self.field_rows,
                &self.conditions,
                out,
            );
            self.skill_id = -1;
        } else if closed.ends_with("ffects") {
            self.in_effects = false;
        } else if closed.ends_with("onditions") {
            self.cond_block = None;
        } else if closed == "condition" {
            if let (Some(block), Some(name)) = (&self.cond_block, &self.cur_cond_name)
                && let Ok(scope) = block.parse::<CondScope>()
            {
                self.conditions.push(ParsedCondition {
                    scope,
                    name: name.clone(),
                    params: std::mem::take(&mut self.cur_cond_params),
                    sub_params: std::mem::take(&mut self.cur_cond_sub_params),
                    lists: std::mem::take(&mut self.cur_cond_lists),
                });
            }
            self.cur_cond_name = None;
        } else if closed == "item" && self.in_effects && self.cur_effect_field == "items" {
            self.cur_restoration_groups.push(RestorationGroup {
                chance: self.cur_group_chance,
                items: std::mem::take(&mut self.cur_group_items),
            });
        } else if closed == "effect"
            && self.in_effects
            && let Some(name) = self.cur_effect_name.take()
        {
            self.effects.push(ParsedEffect {
                scope: self.cur_scope,
                name,
                params: self.cur_effect_params.clone(),
                sub_params: std::mem::take(&mut self.cur_effect_sub_params),
                mode: self.cur_effect_mode.clone(),
                groups: std::mem::take(&mut self.cur_restoration_groups),
                armor_condition: self.cur_effect_armor,
                weapon_condition: self.cur_effect_weapon,
                from_level: self.cur_effect_levels.0,
                to_level: self.cur_effect_levels.1,
                from_sub_level: self.cur_effect_levels.2,
                to_sub_level: self.cur_effect_levels.3,
            });
        }
    }
}

/// Warns for gaps a learnable skill can hit, unless every such skill is in
/// `RECORDED_OUT_OF_SCOPE`; the rest log at `info`. Needs the skill trees.
pub fn log_gaps(gaps: &SkillGaps, learnable: &BTreeSet<i32>) {
    fn hits(ids: &BTreeSet<i32>, learnable: &BTreeSet<i32>) -> Vec<i32> {
        let mut hit: Vec<i32> = ids
            .iter()
            .copied()
            .filter(|id| learnable.contains(id))
            .collect();
        hit.sort_unstable();
        hit
    }

    fn named(rows: &[(&String, &BTreeSet<i32>)], learnable: &BTreeSet<i32>) -> String {
        rows.iter()
            .map(|(name, ids)| {
                let shown = hits(ids, learnable)
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join("/");
                format!("{name} (skill {shown})")
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn reasons(rows: &[(&String, &BTreeSet<i32>)], learnable: &BTreeSet<i32>) -> String {
        rows.iter()
            .map(|(name, ids)| {
                let shown = hits(ids, learnable)
                    .iter()
                    .map(|id| format!("{id}: {}", recorded_reason(*id).unwrap_or("?")))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{name} (skill {shown})")
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn summarise(mut top: Vec<(&str, usize)>, cap: usize) -> String {
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let listed = top
            .iter()
            .take(cap)
            .map(|(name, n)| format!("{name}({n})"))
            .collect::<Vec<_>>()
            .join(", ");
        match top.len().saturating_sub(cap) {
            0 => listed,
            rest => format!("{listed}, +{rest} more"),
        }
    }

    for (label, map) in gaps.categories() {
        if map.is_empty() {
            continue;
        }

        let (reachable, off_chronicle): (Vec<_>, Vec<_>) = map
            .iter()
            .partition(|(_, ids)| ids.iter().any(|id| learnable.contains(id)));

        let (recorded, unrecorded): (Vec<_>, Vec<_>) = reachable
            .into_iter()
            .partition(|(_, ids)| is_recorded_decision(ids, learnable));

        if !unrecorded.is_empty() {
            warn!(
                "SkillData: <{label}> — {} name(s) unhandled on skills a player can actually \
                 learn, so those skills are wrong in game: {}. Each of these should be a \
                 recorded decision in `skill_data::RECORDED_OUT_OF_SCOPE` (asserted by \
                 coverage_census::datapack_skill_coverage_census); one that is not on that \
                 list is an unrecorded gap.",
                unrecorded.len(),
                named(&unrecorded, learnable),
            );
        }

        if !recorded.is_empty() {
            info!(
                "SkillData: <{label}> — {} name(s) unhandled on a learnable skill, each a \
                 recorded decision in `skill_data::RECORDED_OUT_OF_SCOPE`: {}.",
                recorded.len(),
                reasons(&recorded, learnable),
            );
        }

        if !off_chronicle.is_empty() {
            let skills: BTreeSet<i32> = off_chronicle
                .iter()
                .flat_map(|(_, ids)| ids.iter().copied())
                .collect();
            let top = off_chronicle
                .iter()
                .map(|(name, ids)| (name.as_str(), ids.len()))
                .collect();
            info!(
                "SkillData: <{label}> — {} unhandled name(s) across {} skill(s), none reachable \
                 from any skill tree: item, NPC and event skills, which parse here but no \
                 player learns. {}",
                off_chronicle.len(),
                skills.len(),
                summarise(top, 12),
            );
        }
    }
}
