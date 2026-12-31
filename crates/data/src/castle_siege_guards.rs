//! `data/residences/castles/*.xml` — Java `CastleData`: the mercenary posting
//! tickets per castle (`<siegeGuards>`, `_siegeGuards` + `SiegeGuardHolder`;
//! 499 `<guard>` rows ship across the nine castles) and the NPCs that stand
//! for the side a castle is on (`<spawns>`, `_spawns` + `CastleSpawnHolder`).
//!
//! Each row binds a **ticket item** to the **guard npc** it posts, how many of
//! that guard a castle may field, and whether it holds its ground. The loader
//! read only `itemId → castleId` until the mercenary system landed, because
//! that was all `ItemAction`'s pickup refusal needed.

use crate::model::castle::CastleSide;
use crate::xml;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;

const CASTLES_DIR: &str = "data/residences/castles";

/// One `<guard>` row — Java `SiegeGuardHolder`.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct SiegeGuardHolder {
    pub castle_id: i32,
    pub item_id: i32,
    pub npc_id: i32,
    /// `npcMaxAmount` — how many of *this* guard the castle may have posted at
    /// once (Java `isAtNpcLimit`).
    pub max_npc_amount: i32,
    /// `stationary="true"` — the mercenary holds its post instead of roaming
    /// (Java `npc.setImmobilized(holder.isStationary())`).
    pub stationary: bool,
}

/// One `<spawns><npc>` row — Java `CastleSpawnHolder`.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct CastleSpawnHolder {
    pub castle_id: i32,
    pub npc_id: i32,
    pub side: CastleSide,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

/// Mercenary ticket item id → the guard it posts, and the side spawns.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CastleSiegeGuards {
    tickets: FxHashMap<i32, SiegeGuardHolder>,
    spawns: Vec<CastleSpawnHolder>,
}

impl CastleSiegeGuards {
    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        let mut tickets = FxHashMap::default();
        let mut spawns = Vec::new();
        let root = format!("{file_path}{CASTLES_DIR}");
        let Ok(entries) = std::fs::read_dir(&root) else {
            return Self { tickets, spawns };
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "xml") {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            parse_file(&content, &mut tickets, &mut spawns);
        }
        Self { tickets, spawns }
    }

    /// Java `CastleData.getSpawnsForSide(castleId, side)`.
    pub fn spawns_for_side(
        &self,
        castle_id: i32,
        side: CastleSide,
    ) -> impl Iterator<Item = &CastleSpawnHolder> {
        self.spawns
            .iter()
            .filter(move |s| s.castle_id == castle_id && s.side == side)
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, item_id: i32, castle_id: i32) {
        self.tickets.insert(
            item_id,
            SiegeGuardHolder {
                castle_id,
                item_id,
                npc_id: 35030,
                max_npc_amount: 2,
                stationary: true,
            },
        );
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_holder_for_test(&mut self, holder: SiegeGuardHolder) {
        self.tickets.insert(holder.item_id, holder);
    }

    /// Java `SiegeGuardManager.getSiegeGuardByItem(castleId, itemId)`.
    #[must_use]
    pub fn by_item(&self, castle_id: i32, item_id: i32) -> Option<&SiegeGuardHolder> {
        self.tickets
            .get(&item_id)
            .filter(|h| h.castle_id == castle_id)
    }

    /// Java `SiegeGuardManager.getSiegeGuardByNpc(castleId, npcId)`.
    #[must_use]
    pub fn by_npc(&self, castle_id: i32, npc_id: i32) -> Option<&SiegeGuardHolder> {
        self.tickets
            .values()
            .find(|h| h.castle_id == castle_id && h.npc_id == npc_id)
    }

    /// Java `SiegeGuardManager.getSiegeGuardByItem(castleId, itemId) != null`.
    #[must_use]
    pub fn is_ticket_of(&self, castle_id: i32, item_id: i32) -> bool {
        self.by_item(castle_id, item_id).is_some()
    }
}

fn parse_file(
    content: &str,
    out: &mut FxHashMap<i32, SiegeGuardHolder>,
    spawns: &mut Vec<CastleSpawnHolder>,
) {
    let mut castle_id = 0;
    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name();
                let attr = |key: &str| xml::attr_i32(&e, key);
                match name.as_ref() {
                    "castle" => castle_id = attr("id").unwrap_or(0),
                    "npc" => {
                        if castle_id > 0
                            && let Some(npc_id) = attr("id")
                        {
                            spawns.push(CastleSpawnHolder {
                                castle_id,
                                npc_id,
                                side: xml::attr_str(&e, "castleSide")
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or_default(),
                                x: attr("x").unwrap_or(0),
                                y: attr("y").unwrap_or(0),
                                z: attr("z").unwrap_or(0),
                                heading: attr("heading").unwrap_or(0),
                            });
                        }
                    }
                    "guard" => {
                        if castle_id > 0
                            && let Some(item_id) = attr("itemId")
                        {
                            out.insert(
                                item_id,
                                SiegeGuardHolder {
                                    castle_id,
                                    item_id,
                                    npc_id: attr("npcId").unwrap_or(0),
                                    max_npc_amount: attr("npcMaxAmount").unwrap_or(0),
                                    stationary: xml::attr_str(&e, "stationary").as_deref()
                                        == Some("true"),
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
