//! `scripts/ai/bosses/Tiat/SeedOfDestruction.xml` — who stands where in the
//! Seed of Destruction's fortress, by the stage ("flag") that calls them.

use rustc_hash::FxHashMap;

use quick_xml::events::{BytesStart, Event};

use crate::data::spawn_data::{Territory, ZoneForm};
use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};

pub const SEED_OF_DESTRUCTION_FILE: &str = "data/scripts/ai/bosses/Tiat/SeedOfDestruction.xml";

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum SodPlace {
    /// x, y, z, heading.
    At(i32, i32, i32, i32),
    /// So many, anywhere in the zone with this id.
    InZone { zone: i32, count: i32 },
}

/// Java `Stage1.SODSpawn`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SodSpawn {
    pub npc_id: i32,
    pub place: SodPlace,
    /// The stage is not over while one of these lives.
    pub must_kill: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SeedOfDestructionData {
    pub zones: FxHashMap<i32, Territory>,
    /// By stage.
    pub spawns: FxHashMap<i32, Vec<SodSpawn>>,
}

impl SeedOfDestructionData {
    pub fn load_from(root: &str) -> Self {
        std::fs::read_to_string(format!("{root}{SEED_OF_DESTRUCTION_FILE}"))
            .map(|content| Self::parse(&content))
            .unwrap_or_default()
    }

    fn parse(content: &str) -> Self {
        let mut out = Self::default();
        let mut in_zones = false;
        let mut zone = 0;
        // The stage and the NPC of the `<spawn>` being read.
        let mut spawn = (0, 0);
        let must_kill = |e: &BytesStart| attr_str(e, "mustKill").as_deref() == Some("true");
        for event in xml::events(content) {
            let e = match &event {
                Event::Start(e) | Event::Empty(e) => e,
                Event::End(e) if e.name().as_ref() == "spawnZones" => {
                    in_zones = false;
                    continue;
                }
                _ => continue,
            };
            let int = |name: &str| attr_i32(e, name).unwrap_or(0);
            match e.name().as_ref() {
                "spawnZones" => in_zones = true,
                "zone" if in_zones => {
                    zone = int("id");
                    let territory = Territory {
                        form: ZoneForm::NPoly {
                            xs: Vec::new(),
                            ys: Vec::new(),
                        },
                        min_z: int("minZ"),
                        max_z: int("maxZ"),
                    };
                    out.zones.insert(zone, territory);
                }
                "point" => {
                    if let Some(ZoneForm::NPoly { xs, ys }) =
                        out.zones.get_mut(&zone).map(|t| &mut t.form)
                    {
                        xs.push(int("x"));
                        ys.push(int("y"));
                    }
                }
                "spawn" => spawn = (int("flag"), int("npcId")),
                name @ ("loc" | "zone") => {
                    let place = if name == "loc" {
                        SodPlace::At(int("x"), int("y"), int("z"), int("heading"))
                    } else {
                        SodPlace::InZone {
                            zone: int("id"),
                            count: int("count"),
                        }
                    };
                    out.spawns.entry(spawn.0).or_default().push(SodSpawn {
                        npc_id: spawn.1,
                        place,
                        must_kill: must_kill(e),
                    });
                }
                _ => {}
            }
        }
        out
    }
}
