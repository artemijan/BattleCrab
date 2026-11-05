//! Port of the fake-player data: `FakePlayerHolder` (the `<fakePlayer>` block
//! of an NPC template, parsed in `NpcData`) and `FakePlayerChatManager`'s
//! `data/FakePlayerChatData.xml`.
//!
//! Java's `FakePlayerData` is three name maps the holder's constructor fills
//! while the template parses. Here they are read straight off the templates
//! ([`crate::data::NpcData::fake_player_proper_name`] and friends): both see
//! exactly the templates that loaded, and none load with `EnableFakePlayers`
//! off.

use crate::data::xml;
use quick_xml::events::{BytesStart, Event};
use tracing::info;

pub const FAKE_PLAYER_CHAT_DATA_FILE: &str = "data/FakePlayerChatData.xml";

/// Java `FakePlayerHolder` — what a fake player looks like in `FakePlayerInfo`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FakePlayerHolder {
    /// `classId` (default 1).
    pub class_id: i32,
    pub hair: i32,
    pub hair_color: i32,
    pub face: i32,
    pub name_color: i32,
    pub title_color: i32,
    pub equip_head: i32,
    /// `equipRHand`: also sent as the dual-hand slot.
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
    pub private_store_type: i32,
    pub private_store_message: String,
    /// `fakePlayerTalkable` (default true): answers whispers and the social
    /// requests (party, trade, duel, …) as a player would.
    pub talkable: bool,
}

impl FakePlayerHolder {
    /// `NpcData`'s `case "fakeplayer"`, with its defaults.
    pub(crate) fn parse(e: &BytesStart) -> Self {
        let int = |key: &str, default: i32| xml::attr_i32(e, key).unwrap_or(default);
        let boolean = |key: &str, default: bool| {
            xml::attr_str(e, key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
        };
        Self {
            class_id: int("classId", 1),
            hair: int("hair", 1),
            hair_color: int("hairColor", 1),
            face: int("face", 1),
            name_color: int("nameColor", 0xFFFFFF),
            title_color: int("titleColor", 0xECF9A2),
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
            fishing: boolean("fishing", false),
            bait_location: (
                int("baitLocationX", 0),
                int("baitLocationY", 0),
                int("baitLocationZ", 0),
            ),
            recommends: int("recommends", 0),
            noble_level: int("nobleLevel", 0),
            hero: boolean("hero", false),
            clan_id: int("clanId", 0),
            pledge_status: int("pledgeStatus", 0),
            sitting: boolean("sitting", false),
            private_store_type: int("privateStoreType", 0),
            private_store_message: xml::attr_str(e, "privateStoreMessage").unwrap_or_default(),
            talkable: boolean("fakePlayerTalkable", true),
        }
    }
}

/// How a chat line is matched — Java's `searchMethod` string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SearchMethod {
    Equals,
    StartsWith,
    /// Every `;`-separated word must occur.
    Contains,
    /// Any other string: Java's `switch` has no case for it, so the line
    /// never answers.
    Other,
}

/// Java `FakePlayerChatHolder`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FakePlayerChatHolder {
    /// `fpcName`: a fake player's proper name, or `ALL`.
    pub fpc_name: String,
    pub search_method: SearchMethod,
    /// `searchText` split on `;`.
    pub search_text: Vec<String>,
    /// `answers` split on `;`.
    pub answers: Vec<String>,
}

/// `FakePlayerChatManager.MESSAGES`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FakePlayerChatData {
    pub messages: Vec<FakePlayerChatHolder>,
}

impl FakePlayerChatData {
    /// `FakePlayerChatManager.load`: the file is read only with both
    /// `EnableFakePlayers` and `FakePlayerChat` on.
    pub fn load_from(file_path: &str, enabled: bool) -> Self {
        if !enabled {
            return Self::default();
        }
        let data = std::fs::read_to_string(format!("{file_path}{FAKE_PLAYER_CHAT_DATA_FILE}"))
            .map(|content| Self::parse(&content))
            .unwrap_or_default();
        info!(
            "FakePlayerChatManager: Loaded {} chat templates.",
            data.messages.len()
        );
        data
    }

    pub(crate) fn parse(content: &str) -> Self {
        let mut messages = Vec::new();
        for event in xml::events(content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "fakePlayerChat" {
                continue;
            }
            let text = |key: &str| xml::attr_str(&e, key).unwrap_or_default();
            // `String.split(";")` drops trailing empty strings.
            let split = |s: String| {
                let mut parts: Vec<String> = s.split(';').map(str::to_string).collect();
                while parts.len() > 1 && parts.last().is_some_and(String::is_empty) {
                    parts.pop();
                }
                parts
            };
            messages.push(FakePlayerChatHolder {
                fpc_name: text("fpcName"),
                search_method: match text("searchMethod").as_str() {
                    "EQUALS" => SearchMethod::Equals,
                    "STARTS_WITH" => SearchMethod::StartsWith,
                    "CONTAINS" => SearchMethod::Contains,
                    _ => SearchMethod::Other,
                },
                search_text: split(text("searchText")),
                answers: split(text("answers")),
            });
        }
        Self { messages }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_chat_file_parses() {
        let data = FakePlayerChatData::load_from(crate::data::DIST_GAME, true);
        assert_eq!(data.messages.len(), 19);
        let first = &data.messages[0];
        assert_eq!(first.fpc_name, "ALL");
        assert_eq!(first.search_method, SearchMethod::Equals);
        assert_eq!(first.search_text, ["hi"]);
        assert_eq!(first.answers, ["hello", "hi", "hi there", "hello there"]);
        let contains = data
            .messages
            .iter()
            .find(|m| m.search_method == SearchMethod::Contains)
            .unwrap();
        assert_eq!(contains.search_text, ["server", "ha", "problem"]);
        assert!(
            FakePlayerChatData::load_from(crate::data::DIST_GAME, false)
                .messages
                .is_empty()
        );
    }
}
