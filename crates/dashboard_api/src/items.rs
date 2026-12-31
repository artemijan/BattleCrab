//! Parsing is line-oriented: each `<item …>` opening tag is one line with `id`,
//! `name`, `type` first.

use std::collections::HashMap;
use std::path::Path;

pub struct ItemDef {
    pub name: String,
    pub kind: String,
    pub icon: Option<String>,
    pub quest: bool,
}

#[derive(Default)]
pub struct Catalog {
    items: HashMap<i32, ItemDef>,
}

impl Catalog {
    /// # Panics
    ///
    /// When one of the patterns here is not a valid regex.
    pub fn load(game_data_dir: &str) -> Catalog {
        if game_data_dir.is_empty() {
            return Catalog::default();
        }
        let dir = Path::new(game_data_dir).join("data/stats/items");
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::warn!(
                    "item catalog disabled — {} is unreadable: {e}",
                    dir.display()
                );
                return Catalog::default();
            }
        };

        // `additionalName` is optional and sits between `name` and `type`.
        let item_tag = regex::Regex::new(
            r#"<item id="(\d+)" name="([^"]*)"(?: additionalName="([^"]*)")? type="(\w+)""#,
        )
        .unwrap();
        let icon_set = regex::Regex::new(r#"<set name="icon" val="([^"]+)""#).unwrap();
        let quest_set = r#"<set name="is_questitem" val="true""#;

        let mut items = HashMap::new();
        let mut current: Option<i32> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "xml") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                tracing::warn!("item catalog: skipping unreadable {}", path.display());
                continue;
            };
            for line in text.lines() {
                if let Some(c) = item_tag.captures(line) {
                    let id: i32 = c[1].parse().unwrap_or(-1);
                    let name = match c.get(3) {
                        Some(extra) => {
                            format!("{} - {}", unescape(&c[2]), unescape(extra.as_str()))
                        }
                        None => unescape(&c[2]),
                    };
                    items.insert(
                        id,
                        ItemDef {
                            name,
                            kind: c[4].to_string(),
                            icon: None,
                            quest: false,
                        },
                    );
                    current = Some(id);
                } else if let Some(c) = icon_set.captures(line)
                    && let Some(def) = current.and_then(|id| items.get_mut(&id))
                {
                    def.icon = Some(c[1].to_lowercase());
                } else if line.contains(quest_set)
                    && let Some(def) = current.and_then(|id| items.get_mut(&id))
                {
                    def.quest = true;
                }
            }
            current = None;
        }

        tracing::info!("item catalog: {} items from {}", items.len(), dir.display());
        Catalog { items }
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&ItemDef> {
        self.items.get(&id)
    }
}

fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_item_files() {
        let root = std::env::temp_dir().join(format!("dashboard_items_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("data/stats/items");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("items.xml"),
            r#"<list>
    <item id="901" name="Sword &amp; Board" type="Weapon">
        <set name="icon" val="icon.Weapon_Test_i00" />
    </item>
    <item id="902" name="Test Mace" additionalName="Acumen" type="Weapon">
        <set name="icon" val="icon.weapon_test_i01" />
    </item>
    <item id="903" name="Old Letter" type="EtcItem">
        <set name="icon" val="icon.etc_test_i00" />
        <set name="is_questitem" val="true" />
    </item>
    <item id="904" name="Bare Shirt" type="Armor">
        <set name="weight" val="10" />
    </item>
</list>"#,
        )
        .unwrap();
        let catalog = Catalog::load(root.to_str().unwrap());
        let _ = std::fs::remove_dir_all(&root);

        let row = |id: i32| {
            let item = catalog.get(id).unwrap_or_else(|| panic!("item {id}"));
            (
                item.name.as_str(),
                item.kind.as_str(),
                item.icon.as_deref(),
                item.quest,
            )
        };
        assert_eq!(
            row(901),
            (
                "Sword & Board",
                "Weapon",
                Some("icon.weapon_test_i00"),
                false
            )
        );
        assert_eq!(
            row(902),
            (
                "Test Mace - Acumen",
                "Weapon",
                Some("icon.weapon_test_i01"),
                false
            )
        );
        assert_eq!(
            row(903),
            ("Old Letter", "EtcItem", Some("icon.etc_test_i00"), true)
        );
        assert_eq!(row(904), ("Bare Shirt", "Armor", None, false));
    }

    #[test]
    fn a_missing_directory_yields_an_empty_catalog() {
        assert!(Catalog::load("/nonexistent").get(57).is_none());
        assert!(Catalog::load("").get(57).is_none());
    }
}
