//! `General.ini`'s `Custom*Load` family and the two `HtmCache.loadFile`
//! content keys.
//!
//! `NpcData` once read `stats/npcs` without its `custom/` subdirectory, so the
//! TvT event manager had no template and `//event_start TvT` spawned nothing.
//! `tvt_tests` registers that template by hand, which is how the gap survived.

use super::effect_scope_tests::with_datapack_file;
use data::htm_cache::{HtmlSettings, strip_htm_with};

/// `load(root, custom)` with the key on, then off, over a datapack whose `dir`
/// holds `stock` and whose `dir/custom` holds `custom`.
fn with_and_without_overlay<T>(
    name: &str,
    dir: &str,
    stock: &str,
    custom: &str,
    load: impl Fn(&str, bool) -> T,
) -> [T; 2] {
    with_datapack_file(name, dir, stock, |root| {
        let overlay = std::path::Path::new(root).join(dir).join("custom");
        std::fs::create_dir_all(&overlay).unwrap();
        std::fs::write(overlay.join("custom.xml"), custom).unwrap();
        [load(root, true), load(root, false)]
    })
}

/// `CustomNpcData`: `stats/npcs/custom/` is read after the main directory, so
/// it adds templates and its version of an id wins. Off, only the overlay goes.
#[test]
fn custom_npcs_are_laid_over_the_stock_ones() {
    let [on, off] = with_and_without_overlay(
        "custom_npcs",
        data::npc_data::NPCS_DIR,
        r#"<list><npc id="1" type="Folk" name="Stock"></npc><npc id="2" type="Folk" name="Stock"></npc></list>"#,
        r#"<list><npc id="2" type="Folk" name="Custom"></npc><npc id="3" type="Folk" name="Custom"></npc></list>"#,
        data::NpcData::load_from_with,
    );
    let names = |npcs: &data::NpcData| [1, 2, 3].map(|id| npcs.get(id).map(|t| t.name.clone()));
    let some = |name: &str| Some(name.to_string());
    assert_eq!(names(&on), [some("Stock"), some("Custom"), some("Custom")]);
    assert_eq!(names(&off), [some("Stock"), some("Stock"), None]);
}

/// `CustomSkillsLoad`, the same for `stats/skills/custom/`.
#[test]
fn custom_skills_are_laid_over_the_stock_ones() {
    let [on, off] = with_and_without_overlay(
        "custom_skills",
        data::skill_data::SKILLS_DIR,
        r#"<list><skill id="1" toLevel="1" name="Stock"></skill><skill id="2" toLevel="1" name="Stock"></skill></list>"#,
        r#"<list><skill id="2" toLevel="1" name="Custom"></skill><skill id="3" toLevel="1" name="Custom"></skill></list>"#,
        data::SkillData::load_from_with,
    );
    let names =
        |skills: &data::SkillData| [1, 2, 3].map(|id| skills.get(id, 1).map(|s| s.name.clone()));
    let some = |name: &str| Some(name.to_string());
    assert_eq!(names(&on), [some("Stock"), some("Custom"), some("Custom")]);
    assert_eq!(names(&off), [some("Stock"), some("Stock"), None]);
}

/// `CheckHtmlEncoding` is a **diagnostic**: a non-ASCII file still loads and is
/// still served. Pinned because the obvious wrong implementation — refusing the
/// file — would blank every dialog an operator localised.
#[test]
fn the_encoding_check_does_not_change_the_content() {
    let on = HtmlSettings {
        check_encoding: true,
    };
    let html = "<html><body>Grüße</body></html>";
    assert_eq!(
        strip_htm_with(html, on, "dist/game/data/html/x.htm"),
        html,
        "the file is served unchanged; the key only logs"
    );
}
