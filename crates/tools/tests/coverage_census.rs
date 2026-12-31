use std::path::Path;

use data::skill_data::{RECORDED_OUT_OF_SCOPE, SkillData};

mod common;
use common::{DIST, learnable};

#[test]
fn datapack_skill_coverage_census() {
    let sd = SkillData::load_from(DIST);
    let learn = learnable();
    assert!(
        learn.iter().any(|&id| sd.get(id, 1).is_some()),
        "the datapack is read"
    );
    for (label, unhandled) in sd.gaps().categories() {
        assert!(
            unhandled.is_empty(),
            "<{label}>: unhandled name → skill ids: {unhandled:?}"
        );
    }
    let stale: Vec<_> = RECORDED_OUT_OF_SCOPE.iter().collect();
    assert!(stale.is_empty(), "ported, so take off the list: {stale:?}");
}

fn sources(dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("readable").flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !path.ends_with("target") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(std::fs::read_to_string(&path).expect("UTF-8"));
        }
    }
}

/// No deferral is marked in the sources: a gap is closed, not tagged.
///
/// A marker is `TODO` with a tag in parentheses, of any family; prose about one
/// has a `<`, a quote or a space in the parentheses.
#[test]
fn deferral_markers_match_the_recorded_inventory() {
    let is_tag = |tag: &str| {
        !tag.is_empty()
            && tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_+?/".contains(c))
    };
    let mut files = Vec::new();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    sources(crates.expect("crates/"), &mut files);
    let markers: Vec<&str> = files
        .iter()
        .flat_map(|text| text.split("TODO(").skip(1))
        .filter_map(|rest| rest.split_once(')'))
        .map(|(tag, _)| tag)
        .filter(|tag| is_tag(tag))
        .collect();
    assert!(markers.is_empty(), "deferrals in the sources: {markers:?}");
}
