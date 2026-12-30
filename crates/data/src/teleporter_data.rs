//! Port of `data/xml/TeleporterData` + `model/teleporter/{TeleportHolder,
//! TeleportLocation}` (G15.5): every gatekeeper's named teleport lists from
//! `data/teleporters/**` (town/castle/clanhall/fortress/others). The runtime
//! flow (`showTeleports`/`teleport` bypasses, fees) lives in
//! `game_loop/teleporter.rs`.

use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use super::item_data::ADENA_ID;
use crate::xml;
use crate::xml::attr_str;

pub const TELEPORTERS_DIR: &str = "data/teleporters";

/// Java `enums/TeleportType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TeleportType {
    Normal,
    Hunting,
    NoblesToken,
    NoblesAdena,
    Other,
}

impl TeleportType {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "NORMAL" => Self::Normal,
            "HUNTING" => Self::Hunting,
            "NOBLES_TOKEN" => Self::NoblesToken,
            "NOBLES_ADENA" => Self::NoblesAdena,
            "OTHER" => Self::Other,
            _ => return None,
        })
    }

    /// The list's default name when the XML gives none (`type.name()`).
    pub fn default_name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Hunting => "HUNTING",
            Self::NoblesToken => "NOBLES_TOKEN",
            Self::NoblesAdena => "NOBLES_ADENA",
            Self::Other => "OTHER",
        }
    }
}

/// Java `TeleportLocation` — one destination line. `id` is the position in
/// the holder's list (Java `registerLocation`'s running index), which is what
/// the html buttons send back.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TeleportLocation {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Display name — most dist lines use `npcStringId` instead.
    pub name: Option<String>,
    /// Client fstring id for the destination name (-1 = none, use `name`).
    pub npc_string_id: i32,
    pub fee_id: i32,
    pub fee_count: i64,
    /// `castleId` — the castle(s) whose siege blocks this destination
    /// (Java `TeleportLocation._castleId`, a `;`-separated list). Empty for
    /// most lines.
    pub castle_ids: Vec<i32>,
}

/// Java `TeleportHolder` minus the html/teleport behavior (game-loop side).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TeleportHolder {
    pub name: String,
    pub teleport_type: TeleportType,
    pub locations: Vec<TeleportLocation>,
}

impl TeleportHolder {
    /// `TeleportHolder.isNoblesse()`.
    pub fn is_noblesse(&self) -> bool {
        matches!(
            self.teleport_type,
            TeleportType::NoblesToken | TeleportType::NoblesAdena
        )
    }

    /// `TeleportHolder.isNormalTeleport()` — the lists whose fee waives below
    /// the free-teleport level.
    pub fn is_normal_teleport(&self) -> bool {
        matches!(
            self.teleport_type,
            TeleportType::Normal | TeleportType::Hunting
        )
    }
}

/// One list's `questZoneId` attributes, in location order (`None` where a
/// line carries none).
type QuestZones = Vec<Option<i32>>;

/// npc template id → list name → holder.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct TeleporterData {
    teleporters: FxHashMap<i32, FxHashMap<String, TeleportHolder>>,
    /// npc template id → list name → each location's `questZoneId` (Java
    /// `TeleportLocation._questZoneId`), kept beside the holders and read
    /// through [`TeleporterData::quest_zone_id`].
    quest_zones: FxHashMap<i32, FxHashMap<String, QuestZones>>,
}

impl TeleporterData {
    pub fn load_from(file_path: &str) -> Self {
        let mut teleporters = FxHashMap::default();
        let mut quest_zones = FxHashMap::default();
        for path in &xml::xml_files_under(format!("{file_path}{TELEPORTERS_DIR}")) {
            parse_file(path, &mut teleporters, &mut quest_zones);
        }
        info!(
            "TeleporterData: Loaded {} npc teleporters.",
            teleporters.len()
        );
        Self {
            teleporters,
            quest_zones,
        }
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            teleporters: FxHashMap::default(),
            quest_zones: FxHashMap::default(),
        }
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, npc_id: i32, holder: TeleportHolder) {
        self.teleporters
            .entry(npc_id)
            .or_default()
            .insert(holder.name.clone(), holder);
    }

    /// `TeleporterData.getHolder(npcId, listName)`.
    pub fn holder(&self, npc_id: i32, list_name: &str) -> Option<&TeleportHolder> {
        self.teleporters.get(&npc_id)?.get(list_name)
    }

    /// `TeleportLocation.getQuestZoneId()` of the list's `loc_index`-th
    /// location. `None` for a line with no `questZoneId` attribute: Java
    /// defaults the field to 0, which makes every such line a "quest"
    /// destination for a player whose selected quest zone is 0 — a Java bug,
    /// fixed by keeping "no attribute" apart from zone 0.
    pub fn quest_zone_id(&self, npc_id: i32, list_name: &str, loc_index: usize) -> Option<i32> {
        *self
            .quest_zones
            .get(&npc_id)?
            .get(list_name)?
            .get(loc_index)?
    }

    pub fn teleporter_count(&self) -> usize {
        self.teleporters.len()
    }
}

fn parse_file(
    path: &std::path::Path,
    out: &mut FxHashMap<i32, FxHashMap<String, TeleportHolder>>,
    zones_out: &mut FxHashMap<i32, FxHashMap<String, QuestZones>>,
) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    parse_str(&content, path, out, zones_out);
}

/// One file's teleporters; `path` is only named in the log.
fn parse_str(
    content: &str,
    path: &std::path::Path,
    out: &mut FxHashMap<i32, FxHashMap<String, TeleportHolder>>,
    zones_out: &mut FxHashMap<i32, FxHashMap<String, QuestZones>>,
) {
    // Per `<npc>` element: the named lists being built plus the alias ids from
    // a nested `<npcs><npc id=…/></npcs>` block (which shares the same lists).
    let mut npc_id: Option<i32> = None;
    let mut lists: FxHashMap<String, TeleportHolder> = FxHashMap::default();
    let mut alias_ids: Vec<i32> = Vec::new();
    let mut in_npcs = false;
    let mut current: Option<TeleportHolder> = None;
    // The `questZoneId`s of the lists being built, in step with `lists` and
    // `current`.
    let mut zone_lists: FxHashMap<String, QuestZones> = FxHashMap::default();
    let mut current_zones: QuestZones = Vec::new();

    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let attr = |key: &str| attr_str(&e, key);
                match e.name().as_ref() {
                    "npcs" => in_npcs = true,
                    "npc" if in_npcs => {
                        if let Some(id) = attr("id").and_then(|v| v.parse().ok()) {
                            alias_ids.push(id);
                        }
                    }
                    "npc" => {
                        npc_id = attr("id").and_then(|v| v.parse().ok());
                        lists.clear();
                        zone_lists.clear();
                        alias_ids.clear();
                    }
                    "teleport" => {
                        let Some(teleport_type) =
                            attr("type").as_deref().and_then(TeleportType::parse)
                        else {
                            warn!("TeleporterData: bad teleport type in {}.", path.display());
                            continue;
                        };
                        let name = attr("name")
                            .unwrap_or_else(|| teleport_type.default_name().to_string());
                        current = Some(TeleportHolder {
                            name,
                            teleport_type,
                            locations: Vec::new(),
                        });
                        current_zones = Vec::new();
                    }
                    "location" => {
                        if let Some(holder) = current.as_mut() {
                            let num = |key: &str| attr(key).and_then(|v| v.parse::<i64>().ok());
                            let (Some(x), Some(y), Some(z)) = (num("x"), num("y"), num("z")) else {
                                continue;
                            };
                            current_zones.push(num("questZoneId").map(|v| v as i32));
                            holder.locations.push(TeleportLocation {
                                x: x as i32,
                                y: y as i32,
                                z: z as i32,
                                name: attr("name"),
                                npc_string_id: num("npcStringId").unwrap_or(-1) as i32,
                                castle_ids: attr("castleId")
                                    .map(|v| {
                                        v.split(';')
                                            .filter_map(|p| p.trim().parse::<i32>().ok())
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                                fee_id: num("feeId").unwrap_or(ADENA_ID as i64) as i32,
                                fee_count: num("feeCount").unwrap_or(0),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "npcs" => in_npcs = false,
                "teleport" => {
                    if let Some(holder) = current.take() {
                        // Java warns on duplicates and keeps the first
                        // (`putIfAbsent`).
                        if lists.contains_key(&holder.name) {
                            warn!(
                                "TeleporterData: duplicate teleport list ({}) in {}.",
                                holder.name,
                                path.display()
                            );
                        } else {
                            zone_lists
                                .insert(holder.name.clone(), std::mem::take(&mut current_zones));
                            lists.insert(holder.name.clone(), holder);
                        }
                    }
                }
                "npc" if !in_npcs => {
                    // `registerTeleportList`: `computeIfAbsent(npcId).putAll(…)`,
                    // so an npc in two files (Lias 34265, Minerva 30836, …)
                    // keeps the lists of both, a same-named list taking the
                    // later file's. Round 13: the port replaced the whole map.
                    //
                    // Kept fixed: Java registers the `<npcs>` aliases when it
                    // reaches that element, with the lists parsed so far, and
                    // every dist file puts `<npcs>` first, so all 16 alias
                    // blocks get nothing (Chamberlain of Darkness 36657, the
                    // Snow teleporters 4317-4323, …). The port files the
                    // aliases at `</npc>` with the whole set.
                    if let Some(id) = npc_id.take() {
                        for alias in alias_ids.drain(..) {
                            out.entry(alias).or_default().extend(lists.clone());
                            zones_out
                                .entry(alias)
                                .or_default()
                                .extend(zone_lists.clone());
                        }
                        out.entry(id)
                            .or_default()
                            .extend(std::mem::take(&mut lists));
                        zones_out
                            .entry(id)
                            .or_default()
                            .extend(std::mem::take(&mut zone_lists));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files read in turn, as `load_from` does.
    fn teleporters(files: &[&str]) -> TeleporterData {
        let mut data = TeleporterData::empty();
        for xml in files {
            parse_str(
                xml,
                std::path::Path::new("made_up.xml"),
                &mut data.teleporters,
                &mut data.quest_zones,
            );
        }
        data
    }

    const FIRST: &str = r#"<list>
        <npc id="1">
            <npcs><npc id="2" /></npcs>
            <teleport type="NORMAL">
                <location npcStringId="7" x="10" y="20" z="-30" feeCount="100" castleId="1;2" questZoneId="0" />
                <location name="Harbor" x="11" y="21" z="-31" feeId="13722" />
                <location x="12" />
            </teleport>
            <teleport type="NORMAL"><location x="0" y="0" z="0" /></teleport>
            <teleport type="NOBLES_TOKEN" name="noble"><location x="13" y="23" z="-33" /></teleport>
            <teleport type="NOWHERE"><location x="0" y="0" z="0" /></teleport>
        </npc>
        <npc id="3">
            <teleport type="OTHER"><location x="14" y="24" z="-34" /></teleport>
        </npc>
    </list>"#;

    /// A list without a name takes its type's; the first of two same-named
    /// lists is kept; a location needs its three coordinates.
    #[test]
    fn a_teleporter_reads_its_lists() {
        let data = teleporters(&[FIRST]);
        let normal = data.holder(1, "NORMAL").expect("the NORMAL list");
        assert_eq!(normal.teleport_type, TeleportType::Normal);
        assert!(normal.is_normal_teleport() && !normal.is_noblesse());
        let [gludin, harbor] = normal.locations.as_slice() else {
            panic!("two locations, got {:?}", normal.locations);
        };
        assert_eq!((gludin.x, gludin.y, gludin.z), (10, 20, -30));
        assert_eq!((gludin.npc_string_id, gludin.fee_count), (7, 100));
        assert_eq!(gludin.fee_id, ADENA_ID);
        assert_eq!(gludin.castle_ids, [1, 2]);
        assert_eq!(harbor.name.as_deref(), Some("Harbor"));
        assert_eq!((harbor.npc_string_id, harbor.fee_count), (-1, 0));
        assert_eq!(harbor.fee_id, 13722);
        assert!(harbor.castle_ids.is_empty());

        let noble = data.holder(1, "noble").expect("the named list");
        assert!(noble.is_noblesse() && !noble.is_normal_teleport());
        assert!(data.holder(1, "NOBLES_TOKEN").is_none());
        assert!(data.holder(1, "NOWHERE").is_none(), "an unknown type");

        // Zone 0 is a zone; no attribute is none.
        assert_eq!(data.quest_zone_id(1, "NORMAL", 0), Some(0));
        assert_eq!(data.quest_zone_id(1, "NORMAL", 1), None);
        assert_eq!(data.quest_zone_id(1, "NORMAL", 2), None);
    }

    /// An `<npcs>` alias gets the whole set of its npc, and only of that one.
    #[test]
    fn an_alias_shares_its_npcs_lists() {
        let data = teleporters(&[FIRST]);
        assert_eq!(data.teleporter_count(), 3);
        for list in ["NORMAL", "noble"] {
            assert!(data.holder(2, list).is_some(), "{list}");
            assert!(data.holder(3, list).is_none(), "{list}");
        }
        assert_eq!(data.quest_zone_id(2, "NORMAL", 0), Some(0));
        assert!(data.holder(2, "OTHER").is_none(), "npc 3's");
    }

    /// An npc in two files keeps the lists of both; a same-named list is the
    /// later file's.
    #[test]
    fn a_later_file_adds_to_an_npcs_lists() {
        let data = teleporters(&[
            FIRST,
            r#"<npc id="1">
                <teleport type="HUNTING"><location x="40" y="0" z="0" /></teleport>
                <teleport type="NOBLES_ADENA" name="noble"><location x="41" y="0" z="0" questZoneId="5" /></teleport>
            </npc>"#,
        ]);
        assert!(data.holder(1, "NORMAL").is_some());
        assert!(data.holder(1, "HUNTING").is_some());
        let noble = data.holder(1, "noble").expect("the later list");
        assert_eq!(noble.teleport_type, TeleportType::NoblesAdena);
        assert_eq!(noble.locations[0].x, 41);
        assert_eq!(data.quest_zone_id(1, "noble", 0), Some(5));
        assert_eq!(
            data.holder(2, "noble").map(|h| h.teleport_type),
            Some(TeleportType::NoblesToken),
            "the alias is not in the later file"
        );
    }
}
