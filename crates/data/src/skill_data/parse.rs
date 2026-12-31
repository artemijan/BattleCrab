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
            Event::Text(txt) => {
                let text = txt.into_inner();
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

/// The state [`parse_str`] carries from one XML event to the next.
struct SkillParser {
    // Current `<skill>` being built (id/name/toLevel + the generic field map).
    skill_id: i32,
    skill_name: String,
    display_id: Option<i32>,
    /// `<skill fromLevel toLevel>`, Java's defaults 1 and 0.
    level_range: (i32, i32),
    values: LeveledValues,
    cur_field: String,
    pending_level: i32,

    /// Effects collected for the current skill: (xml name, per-level params
    /// keyed by param name — `amount` for stat modifiers, `power` for the
    /// instant damage/heal handlers —, mode, `RestorationRandom` groups).
    effects: Vec<ParsedEffect>,
    /// The current `<effect>`'s level-range attributes (Java `NamedParamInfo`).
    cur_effect_levels: (Option<i32>, Option<i32>, Option<i32>, Option<i32>),
    in_effects: bool,
    cur_scope: EffectScope,
    /// Which `<*onditions>` block is open, for the coverage record: Java's three
    /// `SkillConditionScope`s (`conditions`/`targetConditions`/
    /// `passiveConditions`). `in_conditions` above stays GENERAL-only, since
    /// that is the only block `op_exist_npc` may be read from.
    cond_block: Option<String>,
    /// Conditions collected for the current skill, all three scopes.
    conditions: Vec<ParsedCondition>,
    cur_cond_params: LeveledValues,
    cur_cond_sub_params: FxHashMap<String, Vec<RangedRow>>,
    cur_cond_lists: FxHashMap<String, Vec<String>>,
    cur_cond_name: Option<String>,
    cur_cond_field: String,
    /// Ranged `<value>` rows (fromLevel/fromSubLevel bounds) — collected raw
    /// per skill field / effect param, resolved at finalize.
    pending_range: Option<RangedRow>,
    field_rows: FxHashMap<String, Vec<RangedRow>>,
    cur_effect_sub_params: FxHashMap<String, Vec<RangedRow>>,
    cur_effect_name: Option<String>,
    cur_effect_params: LeveledValues,
    cur_effect_mode: String,
    cur_effect_field: String,
    /// OR of `ArmorType::mask_bit`s from the current effect's `<armorType>`
    /// list (`ConditionUsingItemType`); 0 = no armor condition. Reset per effect.
    cur_effect_armor: u8,
    /// OR of `WeaponType::mask_bit`s from the current effect's `<weaponType>`
    /// list; 0 = no weapon condition. Reset per effect.
    cur_effect_weapon: u32,

    /// `RestorationRandom`'s `<items><item chance="30"><item id=".." count=".."
    /// /></item></items>` shape doesn't fit the scalar/leveled-value model
    /// above (a list of chance-weighted item groups), so it's tracked
    /// separately: `cur_restoration_groups` accumulates finished groups for
    /// the current `<effect>`, `cur_group_chance`/`cur_group_items` build the
    /// group currently open.
    cur_restoration_groups: Vec<RestorationGroup>,
    cur_group_chance: f64,
    cur_group_items: Vec<RestorationItem>,

    /// Tag-name stack relative to `<skill>` (path[0] == "skill" once inside one).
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

    /// A self-closing element.
    fn on_empty(&mut self, e: &BytesStart<'_>, out: &mut ParsedSkills) {
        // A param-less `<condition name="X" />` — by far the common
        // shape (`OpCanEscape`, `CanSummon`, `EquipShield`, …). No
        // Start/End pair fires for an `Empty`, so the coverage record
        // has to happen here as well or the census under-reports.
        if self.path.len() == 2
            && e.name().as_ref() == "condition"
            && let Some(block) = &self.cond_block
        {
            // No Start/End pair fires for an `Empty`, so the param-less
            // condition has to be pushed here or it is lost — which is
            // most of them (`CanSummon`, `EquipShield`, `OpCanEscape`…).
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
        // Self-closing leaf (e.g. an attribute-only tag with no text).
        // Not pushed onto `path` since no matching `End` event follows
        // — the one shape this loader reads here is `RestorationRandom`'s
        // inner `<item id=".." count=".."/>`, sitting right inside an
        // open group (`path` still at the group's depth, 5).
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
            // `ChangeBody`'s `<templates><item templateId=".."
            // minChance=".." maxChance=".."/>`: kept as a scalar
            // `templates` param, `id,min,max` rows joined by `;`.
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
            // A param-less self-closing `<effect name="X" />` (Spoil,
            // Sweeper, ConsumeBody, …). No Start/End pair fires for an
            // `Empty` element, so capture it here with empty params —
            // otherwise the effect is silently dropped and the skill
            // becomes a no-op.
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

    /// An opening tag.
    fn on_start(&mut self, e: &BytesStart<'_>, out: &mut ParsedSkills) {
        let name = e.name().as_ref().to_owned();

        // Coverage record (PLAN_G34 §S0) — every `<condition>` in any
        // of the three scopes, ported or not; `record_condition` drops
        // the one that *is* enforced. Sits ahead of the branch chain
        // because the chain only descends into the GENERAL block.

        if self.path.is_empty() {
            if name != "skill" {
                // The `<list>` document root (or anything else outside
                // a `<skill>`) is not tracked — the stack is relative
                // to `<skill>`, see its matching End guard below.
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
            // Any `<*Effects>` block opens the effect section; which one
            // it is decides the scope every effect inside gets.
            if name.ends_with("ffects") {
                self.in_effects = true;
                self.cur_scope = name.parse().unwrap_or(EffectScope::Other);
            } else if name.ends_with("onditions") {
                // Salvation's legacy `<conditions msgId addName>`
                // blocks share this name with the skill-condition
                // block. Java's `SkillData` reads only `<condition>`
                // children of either, so a legacy block's `<and>`/
                // `<not>`/`<player>` tree yields nothing — the same
                // outcome here, since only `condition` is matched below.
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
            // `<condition><amount><value level="2">…` — same shape as an
            // effect param one level shallower.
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
            // `RestorationRandom`'s outer `<item chance="30">` group tag.
            self.cur_group_chance = attr_f64(e, "chance").unwrap_or(0.0);
            self.cur_group_items = Vec::new();
        }
        self.path.push(name);
    }

    /// A non-empty, trimmed text node.
    fn on_text(&mut self, text: &str) {
        if self.cond_block.is_some() {
            match self.path.len() {
                // `<condition><range>10</range>` — a plain scalar param,
                // stored at level 0 so `value_at`'s fallback finds it at
                // every level.
                4 => {
                    self.cur_cond_params
                        .entry(self.cur_cond_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                // `<condition><weaponType><item>DUAL</item>…` — the two
                // list-valued params in this datapack.
                5 if self.path.last().is_some_and(|t| t == "item") => {
                    self.cur_cond_lists
                        .entry(self.cur_cond_field.clone())
                        .or_default()
                        .push(text.to_string());
                }
                // `<condition><amount><value …>` — level table, with
                // ranged rows resolved per (level, sub) at finalize.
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
            // `<effect><armorType><item>MAGIC</item>...` — OR each armor
            // kind's bit into the effect's condition mask.
            self.cur_effect_armor |= text.parse::<ArmorType>().unwrap_or_default().mask_bit();
        } else if self.in_effects && self.cur_effect_field == "weaponType" && self.path.len() == 5 {
            // `<effect><weaponType><item>BOW</item>...` — OR each weapon
            // kind's bit into the effect's weapon-condition mask.
            self.cur_effect_weapon |= text.parse::<WeaponType>().unwrap_or_default().mask_bit();
        } else if self.in_effects {
            match self.path.len() {
                // Kept in the params as well, as Java's `StatSet` has
                // it: the handlers that default an absent `<mode>` to
                // something other than `DIFF` (`AbnormalTimeChange`,
                // `KarmaCount`, `AbsorbDamage`) read it there.
                4 if self.cur_effect_field == "mode" => {
                    self.cur_effect_mode = text.to_string();
                    self.cur_effect_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                // Directly under `<effect><param>SCALAR</param>`.
                4 => {
                    self.cur_effect_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                // `Restoration`'s `<items><itemId>…</itemId>…</items>`
                // (the 28 "+N … Pack" skills): read as the flat params
                // the handler asks for. F274: Java nests them in a
                // `StatSet` under `items`, reads itemId 0 and gives
                // nothing.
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
                // `<effect><param><value fromLevel=… [fromSubLevel=…]>`
                // — a ranged (possibly computed) row.
                5 if self.pending_range.is_some() => {
                    let mut row = self.pending_range.take().expect("checked");
                    row.text = text.to_string();
                    self.cur_effect_sub_params
                        .entry(self.cur_effect_field.clone())
                        .or_default()
                        .push(row);
                }
                // `<effect><param><value level="N">...`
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
                // `<field>SCALAR</field>` directly under `<skill>`.
                2 => {
                    self.values
                        .entry(self.cur_field.clone())
                        .or_default()
                        .insert(0, text.to_string());
                }
                // `<field><value fromLevel=… [fromSubLevel=…]>` — a
                // ranged (possibly computed) row. Before this branch
                // these rows fell into the level-0 slot below, where
                // the last row's `{…}` text clobbered the field's
                // scalar fallback.
                3 if self.pending_range.is_some() => {
                    let mut row = self.pending_range.take().expect("checked");
                    row.text = text.to_string();
                    self.field_rows
                        .entry(self.cur_field.clone())
                        .or_default()
                        .push(row);
                }
                // `<field><value level="N">...`
                3 => {
                    self.values
                        .entry(self.cur_field.clone())
                        .or_default()
                        .insert(self.pending_level, text.to_string());
                }
                // `<attachSkillList><item><requiredSkillId>…
                // <skillId>…` (Java `AttachSkillHolder.fromStatSet`):
                // kept as one scalar, `required,skill` pairs joined by
                // `;`. Every item on this dist lists the required
                // toggle first and leaves both levels at 1.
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

    /// A closing tag.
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
            // Closes a `RestorationRandom` group (the inner
            // `<item id=".." count=".."/>` is self-closing, so this
            // `End` only ever fires for the outer group tag).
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

/// Boot-time report of everything the skill parser dropped (G34 §S0).
///
/// The parser is **fail-open**: an unrecognised `<effect name>` / `<condition>`
/// / `targetType` / … is silently ignored, so a skill can cast, animate, burn
/// MP and enter reuse while doing nothing. This report exists so that is not
/// rediscovered one player report at a time.
///
/// It reports *why* a gap is ignored rather than only how many there are, by
/// splitting each category against the skill trees:
///
/// * **Reachable** — the name sits on a skill some tree can actually put on a
///   character. That is real parity debt, so the line is a `warn!` naming the
///   exact skill ids: someone can hit it in game today.
/// * **Unreachable** — everything else: a name only on skills no tree
///   references. Ignoring those is a *decision*, so the line is an `info!` —
///   porting them would grow the port without changing anything a player can
///   reach.
///
/// The split needs the skill trees, which is why this runs from
/// `GameData::load` once they are parsed rather than inside
/// `SkillData::load_from` (where the old version could only ever print raw
/// totals, and said so).
///
/// **This is a log line, not the gate.** The authority is
/// `coverage_census::datapack_skill_coverage_census`, which does the same
/// intersection against the raw XML — deliberately not through these loaders,
/// so it cannot measure the port against itself — and asserts a named
/// `(skill_id, reason)` list rather than a count.
///
/// That list is [`super::RECORDED_OUT_OF_SCOPE`], which both readers share, and
/// it splits the reachable half again. A reachable name every one of whose
/// learnable carriers is recorded there is a *decision* and logs at `info!`
/// with its reason; only an unrecorded one is the `warn!`. Without the split
/// the two were one line, so Sweeper's deliberately apply-time `OpSweeper` gate
/// re-raised itself as parity debt on every datapack load — a warning an
/// operator cannot act on, which is how the category as a whole stops being
/// read.
pub fn log_gaps(gaps: &SkillGaps, learnable: &BTreeSet<i32>) {
    /// The learnable ids behind one gap name, ascending.
    fn hits(ids: &BTreeSet<i32>, learnable: &BTreeSet<i32>) -> Vec<i32> {
        let mut hit: Vec<i32> = ids
            .iter()
            .copied()
            .filter(|id| learnable.contains(id))
            .collect();
        hit.sort_unstable();
        hit
    }

    /// `Name (skill 1/2/3); …` — the work list, naming exact ids.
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

    /// `Name (skill 42: <recorded reason>); …` — the decisions, each with the
    /// reason it is not a gap, so the line answers "why" without a code read.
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

    /// Worst-first `Name(count)`, capped so one line stays readable.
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

        // Split the names by whether any skill carrying them is learnable.
        let (reachable, off_chronicle): (Vec<_>, Vec<_>) = map
            .iter()
            .partition(|(_, ids)| ids.iter().any(|id| learnable.contains(id)));

        // A reachable name is only an *alarm* when nobody has decided about
        // it. Split it again by `RECORDED_OUT_OF_SCOPE`: a name whose every
        // learnable carrier is on that list is a decision with a census test
        // behind it, and re-raising it once per datapack load is how a real
        // warning gets trained away.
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
