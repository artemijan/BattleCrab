//! **The quest census**: Salvation's quest scripts against the port's.
//!
//! The denominator is every `Q<id>_<Name>/` folder with a `.java` file under
//! `dist/game/data/scripts/quests`. Not counted: `not_done/` (scripts
//! Mobius never finished) and `MissingQuests.txt` (quests never written);
//! neither is a folder of that shape. The numerator is the quest ids the
//! server registers (`scripts::build_registry`).
//!
//! The figures are checked in: port a quest and the census fails until
//! [`PORTED`] moves, so coverage only moves deliberately.

use std::collections::BTreeSet;

#[allow(dead_code)]
mod common;
use common::DIST;

/// Quests the port registers. 2026-12-08: the 12 class-change quests, the 28
/// Interlude-era ports and Talking Island's newbie chain (10320, 10321,
/// 10541–10544, 10330, 10362–10366).
const PORTED: usize = 557;

/// The ids of the quest scripts in Salvation's dist.
fn java_quests() -> BTreeSet<i32> {
    let dir = format!("{DIST}data/scripts/quests");
    std::fs::read_dir(&dir)
        .expect("quests dir")
        .flatten()
        .filter_map(|entry| {
            let folder = entry.file_name().to_string_lossy().into_owned();
            let (id, _) = folder.strip_prefix('Q')?.split_once('_')?;
            let id = id.parse().ok()?;
            let script = entry.path().join(format!("{folder}.java"));
            script.is_file().then_some(id)
        })
        .collect()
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
    let ported = ported();
    assert_eq!(java.len(), 557, "Salvation's quest scripts");
    let stray: Vec<_> = ported.difference(&java).collect();
    assert!(
        stray.is_empty(),
        "ported quests Salvation does not have: {stray:?}"
    );
    assert_eq!(
        ported.len(),
        PORTED,
        "the port's quest count moved; update PORTED (and the plan)"
    );
}
