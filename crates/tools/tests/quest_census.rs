use std::collections::BTreeSet;

#[allow(dead_code)]
mod common;
use common::DIST;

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
    let (java, ported) = (java_quests(), ported());
    let missing: Vec<_> = java.difference(&ported).collect();
    let stray: Vec<_> = ported.difference(&java).collect();
    assert!(
        missing.is_empty() && stray.is_empty(),
        "Salvation's quests not ported: {missing:?}; ported, but not Salvation's: {stray:?}"
    );
}
