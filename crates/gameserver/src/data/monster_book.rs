//! `data/MonsterBook.xml` — Java's `MonsterBookData`: the cards of the
//! bestiary, each a monster, the faction it counts for and four rewards.

use crate::data::xml::{self, attr_i32, attr_str};
use crate::game_loop::character::faction::Faction;
use quick_xml::events::Event;
use tracing::info;

pub const MONSTER_BOOK_FILE: &str = "data/MonsterBook.xml";

/// `MonsterBookRewardHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CardReward {
    pub kills: i32,
    pub exp: i64,
    pub sp: i64,
    /// Faction points.
    pub points: i32,
}

/// `MonsterBookCardHolder`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Card {
    pub id: i32,
    pub monster: i32,
    pub faction: Faction,
    pub rewards: Vec<CardReward>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MonsterBook {
    pub cards: Vec<Card>,
}

impl MonsterBook {
    pub fn load_from(root: &str) -> Self {
        let Ok(content) = std::fs::read_to_string(format!("{root}{MONSTER_BOOK_FILE}")) else {
            return Self::default();
        };
        let mut cards: Vec<Card> = Vec::new();
        for event in xml::events(&content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            let int = |key: &str| attr_i32(&e, key).unwrap_or(0);
            let long =
                |key: &str| -> i64 { attr_str(&e, key).and_then(|v| v.parse().ok()).unwrap_or(0) };
            match e.name().as_ref() {
                "card" => {
                    let faction = attr_str(&e, "faction").and_then(|f| Faction::from_name(&f));
                    if let Some(faction) = faction {
                        cards.push(Card {
                            id: int("id"),
                            monster: int("monster"),
                            faction,
                            rewards: Vec::new(),
                        });
                    }
                }
                "rewards" => {
                    if let Some(card) = cards.last_mut() {
                        card.rewards.push(CardReward {
                            kills: int("kills"),
                            exp: long("exp"),
                            sp: long("sp"),
                            points: int("points"),
                        });
                    }
                }
                _ => {}
            }
        }
        info!("MonsterBookData: Loaded {} monster data.", cards.len());
        Self { cards }
    }

    pub fn by_id(&self, id: i32) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn by_monster(&self, npc_id: i32) -> Option<&Card> {
        self.cards.iter().find(|c| c.monster == npc_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_has_four_rewards() {
        let book = MonsterBook::load_from(crate::data::DIST_GAME);
        let file =
            std::fs::read_to_string(format!("{}{MONSTER_BOOK_FILE}", crate::data::DIST_GAME))
                .unwrap();
        assert_eq!(book.cards.len(), file.matches("<card ").count());
        for c in &book.cards {
            assert_eq!(c.rewards.len(), 4, "card {}", c.id);
            assert!(c.rewards.is_sorted_by_key(|r| r.kills), "card {}", c.id);
        }
        let first = book.by_monster(23812).unwrap();
        assert_eq!((first.id, first.faction), (1, Faction::BlackbirdClan));
        assert_eq!(first.rewards[3].exp, 108_536_869_840);
    }
}
