//! **The quest census**: Salvation's quest scripts against the port's.
//!
//! The denominator is every `Q<id>_<Name>/` folder with a `.java` file under
//! `dist/game/data/scripts/quests`. Not counted: `not_done/` (scripts
//! Mobius never finished) and `MissingQuests.txt` (quests never written);
//! neither is a folder of that shape. The numerator is the quest ids the
//! server registers (`scripts::build_registry`).
//!
//! The figures are checked in: port a quest and the census fails until
//! [`PORTED`] moves, so coverage only moves deliberately. `dump_quests_tsv`
//! (ignored) writes the full list to `target/quests.tsv`, by level band, as
//! the work list.

use std::collections::{BTreeMap, BTreeSet};

#[allow(dead_code)]
mod common;
use common::DIST;

/// Quests the port registers. 2026-12-08: the 12 class-change quests plus
/// the 28 Interlude-era ports.
const PORTED: usize = 40;

/// Quests ported against Interlude's Java that still need checking against
/// Salvation's. Strike an id off once its quest has been re-checked.
const INTERLUDE_ERA: &[i32] = &[
    32, 33, 34, 35, 36, 37, 42, 43, 44, 109, 110, 111, 124, 125, 126, 210, 344, 420, 421, 617, 620,
    622, 623, 641, 642, 643, 662, 688,
];

/// One Java quest: its id, name and the level its start condition asks for.
struct JavaQuest {
    id: i32,
    name: String,
    min_level: Option<i32>,
}

/// The quest scripts in Salvation's dist.
fn java_quests() -> Vec<JavaQuest> {
    let dir = format!("{DIST}data/scripts/quests");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("quests dir").flatten() {
        let folder = entry.file_name().to_string_lossy().into_owned();
        let Some((id, name)) = folder
            .strip_prefix('Q')
            .and_then(|rest| rest.split_once('_'))
            .and_then(|(id, name)| Some((id.parse::<i32>().ok()?, name.to_string())))
        else {
            continue;
        };
        let Ok(source) = std::fs::read_to_string(entry.path().join(format!("{folder}.java")))
        else {
            continue;
        };
        out.push(JavaQuest {
            id,
            name,
            min_level: min_level(&source),
        });
    }
    out.sort_by_key(|q| q.id);
    out
}

/// The level `addCondMinLevel`/`addCondLevel` (or a `getLevel()` check)
/// asks for: a literal, or a constant declared in the same file; failing
/// those, a `MIN_LEVEL`-style constant. The maximum level reads as 999. Only
/// for grouping the work list.
fn min_level(source: &str) -> Option<i32> {
    let arg = [
        "addCondMinLevel(",
        "addCondLevel(",
        "getLevel() < ",
        "getLevel() >= ",
    ]
    .iter()
    .find_map(|call| {
        let at = source.find(call)? + call.len();
        let arg: String = source[at..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
            .collect();
        Some(arg)
    })
    .or_else(|| {
        ["MIN_LEVEL", "MIN_LVL", "MIN_LV"]
            .into_iter()
            .find(|name| source.contains(&format!("{name} = ")))
            .map(str::to_string)
    })?;
    if arg.ends_with("PLAYER_MAXIMUM_LEVEL") {
        return Some(999);
    }
    if let Ok(level) = arg.parse() {
        return Some(level);
    }
    let decl = format!("{arg} = ");
    let at = source.find(&decl)? + decl.len();
    source[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

fn band(level: Option<i32>) -> &'static str {
    match level {
        None => "unknown",
        Some(..20) => "1-19",
        Some(20..40) => "20-39",
        Some(40..60) => "40-59",
        Some(60..76) => "60-75",
        Some(76..85) => "76-84",
        Some(85..100) => "85-99",
        Some(100..999) => "100+",
        Some(_) => "max level",
    }
}

/// The quest ids the server registers.
fn ported() -> BTreeSet<i32> {
    let registry = gameserver::scripts::build_registry();
    registry
        .names()
        .into_iter()
        .filter_map(|name| registry.quest_id(name))
        .filter(|&id| id > 0)
        .collect()
}

#[test]
fn quest_coverage_matches_the_recorded_figures() {
    let java = java_quests();
    let java_ids: BTreeSet<i32> = java.iter().map(|q| q.id).collect();
    let ported = ported();
    assert_eq!(java.len(), 557, "Salvation's quest scripts");
    let stray: Vec<_> = ported.difference(&java_ids).collect();
    assert!(
        stray.is_empty(),
        "ported quests Salvation does not have: {stray:?}"
    );
    assert_eq!(
        ported.len(),
        PORTED,
        "the port's quest count moved; update PORTED (and the plan)"
    );
    let unported: Vec<_> = INTERLUDE_ERA
        .iter()
        .filter(|id| !ported.contains(id))
        .collect();
    assert!(
        unported.is_empty(),
        "INTERLUDE_ERA lists unported quests: {unported:?}"
    );
}

/// `id<TAB>name<TAB>min level<TAB>band<TAB>status`, by band then id, and a
/// per-band summary on stdout.
#[test]
#[ignore = "reporting aid"]
fn dump_quests_tsv() {
    let ported = ported();
    let mut java = java_quests();
    java.sort_by_key(|q| (q.min_level.unwrap_or(i32::MAX), q.id));
    let mut out = String::new();
    let mut summary: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for q in &java {
        let status = if !ported.contains(&q.id) {
            "todo"
        } else if INTERLUDE_ERA.contains(&q.id) {
            "recheck"
        } else {
            "done"
        };
        let b = band(q.min_level);
        let row = summary.entry(b).or_default();
        row.0 += 1;
        if status == "done" {
            row.1 += 1;
        }
        out.push_str(&format!(
            "{}\t{}\t{}\t{b}\t{status}\n",
            q.id,
            q.name,
            q.min_level.map_or(String::new(), |l| l.to_string())
        ));
    }
    for (b, (all, done)) in &summary {
        println!("{b}: {done}/{all} done");
    }
    let dest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/quests.tsv");
    std::fs::write(&dest, out).unwrap();
    println!("wrote {}", dest.display());
}
