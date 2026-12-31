use crate::game_loop::testutils::with_datapack_file;
use data::htm_cache::{HtmlSettings, strip_htm_with};

fn names_with_and_without_overlay<T>(
    dir: &str,
    entry: impl Fn(i32, &str) -> String,
    load: impl Fn(&str, bool) -> T,
    name: impl Fn(&T, i32) -> Option<String>,
) -> [[Option<String>; 3]; 2] {
    let file =
        |ids: [i32; 2], of: &str| format!("<list>{}</list>", ids.map(|i| entry(i, of)).concat());
    with_datapack_file(dir, &file([1, 2], "Stock"), |root| {
        let overlay = std::path::Path::new(root).join(dir).join("custom");
        std::fs::create_dir_all(&overlay).unwrap();
        std::fs::write(overlay.join("custom.xml"), file([2, 3], "Custom")).unwrap();
        [true, false].map(|custom| {
            let loaded = load(root, custom);
            [1, 2, 3].map(|id| name(&loaded, id))
        })
    })
}

#[test]
fn custom_npcs_and_skills_are_laid_over_the_stock_ones() {
    let npcs = names_with_and_without_overlay(
        data::npc_data::NPCS_DIR,
        |id, name| format!(r#"<npc id="{id}" type="Folk" name="{name}"></npc>"#),
        data::NpcData::load_from_with,
        |npcs, id| npcs.get(id).map(|t| t.name.clone()),
    );
    let skills = names_with_and_without_overlay(
        data::skill_data::SKILLS_DIR,
        |id, name| format!(r#"<skill id="{id}" toLevel="1" name="{name}"></skill>"#),
        data::SkillData::load_from_with,
        |skills, id| skills.get(id, 1).map(|s| s.name.clone()),
    );
    let some = |name: &str| Some(name.to_string());
    for (what, [on, off]) in [("npcs", npcs), ("skills", skills)] {
        assert_eq!(
            on,
            [some("Stock"), some("Custom"), some("Custom")],
            "{what}: on"
        );
        assert_eq!(off, [some("Stock"), some("Stock"), None], "{what}: off");
    }
}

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
