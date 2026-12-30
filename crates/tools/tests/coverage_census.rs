//! **The skill coverage gate**: `SkillGaps` (gameserver `data/skill_data`)
//! records what the skill parser dropped while it read the real datapack, and
//! nothing may be on it. Every entry would be a skill that loads and then
//! behaves wrongly: an effect that does nothing, or a condition Java would have
//! refused the cast on.
//!
//! Lives in the `tools` crate with the rest of the datapack tooling because it
//! is a measurement over the datapack, not server code — and like every other
//! tool here it links the server's own parser, so a verdict here is a verdict
//! in game.

use std::path::Path;

use data::skill_data::{RECORDED_OUT_OF_SCOPE, SkillData};

mod common;
use common::{DIST, learnable};

/// Nothing in the datapack names an effect, scope, condition, target or operate
/// type the port does not handle. A name that shows up came with a datapack
/// change: port it, or, for a skill a player can learn, record it in
/// `skill_data::RECORDED_OUT_OF_SCOPE` with its reason. Without either, the
/// server warns about it on every load.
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
    // An entry left behind would excuse a gap that no longer exists.
    let stale: Vec<_> = RECORDED_OUT_OF_SCOPE.iter().collect();
    assert!(stale.is_empty(), "ported, so take off the list: {stale:?}");
}

/// Every `.rs` file under `dir`, build output aside.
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
