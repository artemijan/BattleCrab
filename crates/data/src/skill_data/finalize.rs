//! One parsed `<skill>` → its built instances: the declared (level, sub-level)
//! pairs, the ranged `<value>` rows resolved per instance, and the enchant
//! routes.

use commons::number::ToNumber;
use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;

use super::build::build_skill;
use super::{LeveledValues, ParsedCondition, ParsedEffect, ParsedSkills, RangedRow, value_at};

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_skill(
    id: i32,
    name: &str,
    display_id: Option<i32>,
    level_range: (i32, i32),
    values: &LeveledValues,
    effects: &[ParsedEffect],
    field_rows: &FxHashMap<String, Vec<RangedRow>>,
    conditions: &[ParsedCondition],
    out: &mut ParsedSkills,
) {
    if id < 0 {
        return;
    }
    if !name.is_empty() {
        out.names.insert(id, name.to_string());
    }
    for (level, subs) in declared_levels(level_range, field_rows, effects, conditions) {
        let max = out.max_levels.entry(id).or_insert(level);
        *max = (*max).max(level);
        for &sub in &subs {
            // Ranged level rows resolved, then (for `sub > 0`) the matching
            // enchant-route rows on top.
            let vals = patched_values(values, field_rows, level, sub);
            let effs = patched_effects(effects, level, sub);
            let mut skill = build_skill(id, name, level, sub, &vals, &effs, conditions, &out.gaps);
            skill.display_id = display_id;
            if sub == 0 {
                out.skills.insert((id, level), skill);
            } else {
                out.enchanted.insert((id, level, sub), skill);
            }
        }
        // `EnchantSkillGroupsData.addRouteForSkill`, called for every built
        // instance whose `subLevel % 1000 == 1`: the route is that first step;
        // the port keeps it as `(first, last)` with `last` the route's highest
        // built step at this level.
        for &first in subs.iter().filter(|&&sub| sub % 1000 == 1) {
            let last = subs
                .range(first..)
                .take_while(|&&sub| sub / 1000 == first / 1000)
                .last()
                .copied()
                .unwrap_or(first);
            out.routes
                .entry((id, level))
                .or_default()
                .push((first, last));
        }
    }
}

/// Resolve `values` for one (level, sub): ranged level rows first (they form
/// the level's base — and `{N+index}` magic-level tables now actually parse),
/// then, for `sub > 0`, the matching enchant-route rows on top. `base` in an
/// expression is the field's value *before* the row applies, `index`/`subIndex`
/// are 1-based offsets into the row's ranges — Java `SkillData.parseValues`.
fn patched_values(
    values: &LeveledValues,
    field_rows: &FxHashMap<String, Vec<RangedRow>>,
    level: i32,
    sub: i32,
) -> LeveledValues {
    if field_rows.is_empty() {
        return values.clone();
    }
    let mut out = values.clone();
    apply_ranged_rows(&mut out, field_rows, level, sub);
    out
}

/// The two passes shared by every ranged-row table (skill values, effect
/// params, condition params): level rows form the base, then — only for
/// `sub > 0` — the matching enchant-route rows patch on top, each resolved
/// against the values written by the passes before it.
pub(super) fn apply_ranged_rows(
    out: &mut LeveledValues,
    rows_by_field: &FxHashMap<String, Vec<RangedRow>>,
    level: i32,
    sub: i32,
) {
    for pass_sub in [false, true] {
        if pass_sub && sub == 0 {
            break;
        }
        for (field, rows) in rows_by_field {
            for r in rows {
                let is_sub_row = r.from_sub > 0;
                if is_sub_row != pass_sub || !(r.from_level <= level && level <= r.to_level) {
                    continue;
                }
                if is_sub_row && !(r.from_sub <= sub && sub <= r.to_sub) {
                    continue;
                }
                if let Some(resolved) = resolve_row(out, field, r, level, sub) {
                    out.entry(field.clone())
                        .or_default()
                        .insert(level, resolved);
                }
            }
        }
    }
}

/// Resolve one ranged row's text: `{…}` through the expression evaluator
/// (`None` drops the row, like Java's exception path), plain text verbatim.
fn resolve_row(
    current: &LeveledValues,
    field: &str,
    r: &RangedRow,
    level: i32,
    sub: i32,
) -> Option<String> {
    let text = r.text.trim();
    if !text.starts_with('{') {
        return Some(text.to_string());
    }
    let vars = crate::skill_expr::ExprVars {
        base: value_at(current, field, level).and_then(|v| v.parse().ok()),
        index: f64::from(level - r.from_level + 1),
        sub_index: if r.from_sub > 0 {
            f64::from(sub - r.from_sub + 1)
        } else {
            0.0
        },
    };
    crate::skill_expr::eval_braced(text, vars).map(fmt_num)
}

/// Format an evaluated number so the downstream `parse::<i32>()`/`::<f64>()`
/// readers both work: whole values print bare (`214`, not `214.0`).
fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v.to_i64())
    } else {
        v.to_string()
    }
}

/// The same two-pass resolution over each effect's ranged param rows.
fn patched_effects(effects: &[ParsedEffect], level: i32, sub: i32) -> Vec<ParsedEffect> {
    effects
        .iter()
        .map(|e| {
            if e.sub_params.is_empty() {
                return e.clone();
            }
            let mut out = e.clone();
            apply_ranged_rows(&mut out.params, &e.sub_params, level, sub);
            out
        })
        .collect()
}

/// The `(level, subLevel)` instances Java's `SkillData.parseDocument` builds
/// for one `<skill>`:
///
/// - `fromLevel..=toLevel` of the `<skill>` element (defaults 1 and 0), at
///   sub-level 0;
/// - every `(level, sub)` an enchant-route row declares — in a skill field, an
///   effect param **or a condition param** (Berserker 10274's route 2 lives
///   only in its `RemainHpPer` condition) — for each level of the row, which
///   may lie past `toLevel` (Superior Aggression Aura 10027 at 9);
/// - an `<effect>`'s own `fromLevel`/`toLevel` range: with a sub-level range,
///   every pair in it; without, sub-level 0 at each level the effect's params
///   do not already key (Mana Burn 292's effects declare levels 6–9 on a
///   `toLevel="1"` skill, and Java builds those levels).
///
/// A plain level row (`fromLevel` without `fromSubLevel`, or `level=`) keys
/// sub-level -1 in Java and declares nothing.
fn declared_levels(
    (from_level, to_level): (i32, i32),
    field_rows: &FxHashMap<String, Vec<RangedRow>>,
    effects: &[ParsedEffect],
    conditions: &[ParsedCondition],
) -> BTreeMap<i32, BTreeSet<i32>> {
    let mut levels: BTreeMap<i32, BTreeSet<i32>> = BTreeMap::new();
    for level in from_level..=to_level {
        levels.entry(level).or_default().insert(0);
    }
    let sub_rows = field_rows
        .values()
        .chain(effects.iter().flat_map(|e| e.sub_params.values()))
        .chain(conditions.iter().flat_map(|c| c.sub_params.values()))
        .flatten()
        // A row with no `toLevel` reads as "every level" here (`ranged_bounds`);
        // Java cannot parse one, so it declares nothing.
        .filter(|r| r.from_sub > 0 && r.to_level != i32::MAX);
    for r in sub_rows {
        for level in r.from_level..=r.to_level {
            levels
                .entry(level)
                .or_default()
                .extend(r.from_sub..=r.to_sub);
        }
    }
    for e in effects {
        let (Some(from), Some(to)) = (e.from_level, e.to_level) else {
            continue;
        };
        for level in from..=to {
            match (e.from_sub_level, e.to_sub_level) {
                (Some(from_sub), Some(to_sub)) => {
                    levels.entry(level).or_default().extend(from_sub..=to_sub);
                }
                _ if !e.keys_level(level) => {
                    levels.entry(level).or_default().insert(0);
                }
                _ => {}
            }
        }
    }
    levels
}
