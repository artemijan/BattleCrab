//! Port of `data/xml/CursedWeaponsManager`'s XML load (`data/CursedWeapons.xml`).
//! Produces the static [`CursedWeapon`] config list; the live wielder state is
//! overlaid at boot from the `cursed_weapons` table (see `game_loop/net.rs`).

use quick_xml::events::Event;

use crate::model::cursed_weapon::CursedWeapon;
use crate::xml::{self, XmlTable, attr_str as attr};

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CursedWeaponData {
    /// The configured weapons, with default (inactive) runtime state.
    pub weapons: Vec<CursedWeapon>,
}

impl XmlTable for CursedWeaponData {
    const FILE: &'static str = "data/CursedWeapons.xml";
    const NAME: &'static str = "CursedWeaponData";
    const ENTRIES: &'static str = "cursed weapons";

    fn parse(&mut self, content: &str) {
        let mut cur: Option<CursedWeapon> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "item" => {
                        cur = Some(CursedWeapon {
                            item_id: attr(&e, "id").and_then(|s| s.parse().ok()).unwrap_or(0),
                            skill_id: attr(&e, "skillId")
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(0),
                            name: attr(&e, "name").unwrap_or_default(),
                            disappear_chance: 0,
                            drop_rate: 0,
                            duration: 0,
                            duration_lost: 0,
                            stage_kills: 0,
                            skill_max_level: 1,
                            is_activated: false,
                            is_dropped: false,
                            player_id: 0,
                            player_reputation: 0,
                            player_pk_kills: 0,
                            nb_kills: 0,
                            end_time: 0,
                            dropped_item_oid: 0,
                        });
                    }
                    tag => {
                        if let Some(cw) = cur.as_mut() {
                            match tag {
                                "disapearChance" => cw.disappear_chance = val(&e),
                                "dropRate" => cw.drop_rate = val(&e),
                                "duration" => cw.duration = val(&e),
                                "durationLost" => cw.duration_lost = val(&e),
                                "stageKills" => cw.stage_kills = val(&e),
                                _ => {}
                            }
                        }
                    }
                },
                Event::End(e) if e.name().as_ref() == "item" => {
                    if let Some(cw) = cur.take()
                        && cw.item_id != 0
                    {
                        self.weapons.push(cw);
                    }
                }
                _ => {}
            }
        }
    }

    fn entries(&self) -> usize {
        self.weapons.len()
    }
}

impl CursedWeaponData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }
}

/// `val="..."` on a child element, parsed to i32.
fn val(e: &quick_xml::events::BytesStart) -> i32 {
    attr(e, "val").and_then(|s| s.parse().ok()).unwrap_or(0)
}
