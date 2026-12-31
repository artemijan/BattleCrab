use crate::xml;
use quick_xml::events::BytesStart;
use rustc_hash::{FxHashMap, FxHashSet};
use tracing::info;

pub const FAKE_PLAYER_CHAT_FILE: &str = "data/FakePlayerChatData.xml";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per attribute of the `<fakePlayer>` element"
)]
pub struct FakePlayerInfo {
    pub class_id: i32,
    pub hair: i32,
    pub hair_color: i32,
    pub face: i32,
    pub name_color: i32,
    pub title_color: i32,
    pub equip_head: i32,
    pub equip_rhand: i32,
    pub equip_lhand: i32,
    pub equip_gloves: i32,
    pub equip_chest: i32,
    pub equip_legs: i32,
    pub equip_feet: i32,
    pub equip_cloak: i32,
    pub equip_hair: i32,
    pub equip_hair2: i32,
    pub agathion_id: i32,
    pub weapon_enchant_level: i32,
    pub armor_enchant_level: i32,
    pub fishing: bool,
    pub bait_location: (i32, i32, i32),
    pub recommends: i32,
    pub noble_level: i32,
    pub hero: bool,
    pub clan_id: i32,
    pub pledge_status: i32,
    pub sitting: bool,
    /// 1 sell, 3 buy, 5 manufacture, 8 package sell.
    pub private_store_type: i32,
    pub private_store_message: String,
    pub talkable: bool,
}

impl FakePlayerInfo {
    pub(crate) fn parse(e: &BytesStart) -> Self {
        let int = |key: &str, default: i32| xml::attr_i32(e, key).unwrap_or(default);
        let flag = |key: &str, default: bool| {
            xml::attr_str(e, key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
        };
        Self {
            class_id: int("classId", 1),
            hair: int("hair", 1),
            hair_color: int("hairColor", 1),
            face: int("face", 1),
            name_color: int("nameColor", 0x00FF_FFFF),
            title_color: int("titleColor", 0x00EC_F9A2),
            equip_head: int("equipHead", 0),
            equip_rhand: int("equipRHand", 0),
            equip_lhand: int("equipLHand", 0),
            equip_gloves: int("equipGloves", 0),
            equip_chest: int("equipChest", 0),
            equip_legs: int("equipLegs", 0),
            equip_feet: int("equipFeet", 0),
            equip_cloak: int("equipCloak", 0),
            equip_hair: int("equipHair", 0),
            equip_hair2: int("equipHair2", 0),
            agathion_id: int("agathionId", 0),
            weapon_enchant_level: int("weaponEnchantLevel", 0),
            armor_enchant_level: int("armorEnchantLevel", 0),
            fishing: flag("fishing", false),
            bait_location: (
                int("baitLocationX", 0),
                int("baitLocationY", 0),
                int("baitLocationZ", 0),
            ),
            recommends: int("recommends", 0),
            noble_level: int("nobleLevel", 0),
            hero: flag("hero", false),
            clan_id: int("clanId", 0),
            pledge_status: int("pledgeStatus", 0),
            sitting: flag("sitting", false),
            private_store_type: int("privateStoreType", 0),
            private_store_message: xml::attr_str(e, "privateStoreMessage").unwrap_or_default(),
            talkable: flag("fakePlayerTalkable", true),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ChatSearch {
    Equals,
    StartsWith,
    Contains,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FakePlayerChat {
    pub fpc_name: String,
    pub search: ChatSearch,
    pub search_text: Vec<String>,
    pub answers: Vec<String>,
}

fn java_split(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = s.split(';').map(str::to_string).collect();
    while parts.len() > 1 && parts.last().is_some_and(String::is_empty) {
        parts.pop();
    }
    parts
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct FakePlayerData {
    names: FxHashMap<String, String>,
    ids: FxHashMap<String, i32>,
    talkable: FxHashSet<String>,
    chat: Vec<FakePlayerChat>,
}

impl FakePlayerData {
    pub(crate) fn register(&mut self, name: &str, npc_id: i32, talkable: bool) {
        self.ids.insert(name.to_string(), npc_id);
        let lowercase = name.to_lowercase();
        if talkable {
            self.talkable.insert(lowercase.clone());
        }
        self.names.insert(lowercase, name.to_string());
    }

    pub fn proper_name(&self, name: &str) -> Option<&str> {
        self.names.get(&name.to_lowercase()).map(String::as_str)
    }

    #[must_use]
    pub fn npc_id_by_name(&self, name: &str) -> Option<i32> {
        self.ids.get(name).copied()
    }

    #[must_use]
    pub fn is_talkable(&self, name: &str) -> bool {
        self.talkable.contains(&name.to_lowercase())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    #[must_use]
    pub fn chat(&self) -> &[FakePlayerChat] {
        &self.chat
    }

    pub fn load_chat(&mut self, root: &str) {
        self.chat.clear();
        let Ok(content) = std::fs::read_to_string(format!("{root}{FAKE_PLAYER_CHAT_FILE}")) else {
            return;
        };
        self.parse_chat(&content);
    }

    fn parse_chat(&mut self, content: &str) {
        for e in xml::elements(content, "fakePlayerChat") {
            let s = |key: &str| xml::attr_str(&e, key).unwrap_or_default();
            self.chat.push(FakePlayerChat {
                fpc_name: s("fpcName"),
                search: xml::attr_parse(&e, "searchMethod").unwrap_or(ChatSearch::Other),
                search_text: java_split(&s("searchText")),
                answers: java_split(&s("answers")),
            });
        }
        info!(
            "FakePlayerChatManager: Loaded {} chat templates.",
            self.chat.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_rows_split_their_texts_and_name_a_search() {
        use ChatSearch::{Contains, Equals, Other, StartsWith};

        let mut d = FakePlayerData::default();
        d.parse_chat(
            r#"<list>
            <fakePlayerChat fpcName="ALL" searchMethod="EQUALS" searchText="hi" answers="hello;hi;;" />
            <fakePlayerChat fpcName="Evi" searchMethod="STARTS_WITH" searchText=";a" answers="b" />
            <fakePlayerChat fpcName="Evi" searchMethod="CONTAINS" searchText="where;go" answers="" />
            <fakePlayerChat fpcName="Evi" searchMethod="equals" searchText="x" answers="y" />
            </list>"#,
        );
        let chat = d.chat();
        let methods: Vec<ChatSearch> = chat.iter().map(|c| c.search).collect();
        assert_eq!(methods, [Equals, StartsWith, Contains, Other]);
        assert_eq!(chat[0].fpc_name, "ALL");
        assert_eq!(chat[0].answers, ["hello", "hi"]);
        assert_eq!(chat[1].search_text, ["", "a"]);
        assert_eq!(chat[2].search_text, ["where", "go"]);
        assert_eq!(chat[2].answers, [""]);
    }

    #[test]
    fn names_ids_and_talkable() {
        let mut d = FakePlayerData::default();
        d.register("Evi", 80_000, true);
        d.register("Mute", 80_001, false);
        assert_eq!(d.proper_name("eVI"), Some("Evi"));
        assert_eq!(d.npc_id_by_name("Evi"), Some(80_000));
        assert!(d.is_talkable("EVI"));
        assert!(!d.is_talkable("mute"));
        assert_eq!(d.proper_name("mute"), Some("Mute"));
        assert_eq!(d.len(), 2);
    }
}
