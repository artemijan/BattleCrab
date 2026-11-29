//! Port of `data/xml/EnsoulData` — `data/stats/ensoul/*.xml`: the soul crystal
//! options an item can carry, the crystals (stones) that grant them, and the
//! fee per stone.
//!
//! * `<option id name desc skillId skillLevel/>` — one ability. It is nothing
//!   but a skill the wearer gets while the weapon is equipped.
//! * `<stone id slotType>` + `<option id/>` children — a soul crystal item and
//!   the options it may grant. `slotType` 1 is a regular slot, 2 the special
//!   (mystic) one.
//! * `<fee stoneId>` — the cost, for that soul crystal, of filling (`first`, `secondary`,
//!   `third`) or replacing (`reNormal`, `reSecondary`, `reThird`) a slot, plus
//!   any `remove` items. Index 2 (`third`/`reThird`) is the special slot.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::xml;

const ENSOUL_DIR: &str = "data/stats/ensoul";

/// Java `EnsoulOption` — an ability and the skill it grants.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnsoulOption {
    pub id: i32,
    pub name: String,
    pub desc: String,
    pub skill_id: i32,
    pub skill_level: i32,
}

/// Java `EnsoulStone` — a soul crystal and the options it can grant.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnsoulStone {
    pub id: i32,
    /// 1 = regular slot, 2 = special slot.
    pub slot_type: i32,
    /// In document order.
    pub options: Vec<i32>,
}

/// Java `EnsoulFee` — one stone's costs, each an `(item_id, count)`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnsoulFee {
    ensoul: [Option<(i32, i64)>; 3],
    resoul: [Option<(i32, i64)>; 3],
    removal: Vec<(i32, i64)>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnsoulData {
    /// Keyed by `stoneId`, the soul crystal's item id.
    fees: HashMap<i32, EnsoulFee>,
    options: HashMap<i32, EnsoulOption>,
    stones: HashMap<i32, EnsoulStone>,
}

impl EnsoulData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        for path in xml::xml_files_under(format!("{file_path}{ENSOUL_DIR}")) {
            match std::fs::read_to_string(&path) {
                Ok(content) => data.parse(&content),
                Err(e) => tracing::warn!("EnsoulData: cannot read {}: {e}", path.display()),
            }
        }
        info!("EnsoulData: Loaded {} fees.", data.fees.len());
        info!("EnsoulData: Loaded {} options.", data.options.len());
        info!("EnsoulData: Loaded {} stones.", data.stones.len());
        data
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The dist has no `<remove>` lines at all, so the extraction path is
    /// only reachable with one supplied by hand.
    #[doc(hidden)]
    pub fn insert_removal_fee_for_test(&mut self, stone_id: i32, fee: Vec<(i32, i64)>) {
        self.fees.entry(stone_id).or_default().removal = fee;
    }

    fn parse(&mut self, content: &str) {
        // The open `<fee>`: its stone, what has been read so far, and whether
        // a `first`/`secondary`/`third` child has been seen.
        let mut fee: Option<(i32, EnsoulFee, bool)> = None;
        let mut stone: Option<EnsoulStone> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => {
                    let self_closing = matches!(event, Event::Empty(_));
                    let name = e.name();
                    let item = || {
                        (
                            xml::attr_i32(e, "itemId").unwrap_or(0),
                            xml::attr_i64(e, "count").unwrap_or(0),
                        )
                    };
                    match name.as_ref() {
                        "fee" => {
                            let stone_id = xml::attr_i32(e, "stoneId").unwrap_or(0);
                            fee = Some((stone_id, EnsoulFee::default(), false));
                        }
                        "first" | "secondary" | "third" => {
                            if let Some((_, f, put)) = fee.as_mut() {
                                let index = match name.as_ref() {
                                    "first" => 0,
                                    "secondary" => 1,
                                    _ => 2,
                                };
                                f.ensoul[index] = Some(item());
                                *put = true;
                            }
                        }
                        "reNormal" | "reSecondary" | "reThird" => {
                            if let Some((_, f, _)) = fee.as_mut() {
                                let index = match name.as_ref() {
                                    "reNormal" => 0,
                                    "reSecondary" => 1,
                                    _ => 2,
                                };
                                f.resoul[index] = Some(item());
                            }
                        }
                        "remove" => {
                            if let Some((_, f, _)) = fee.as_mut() {
                                f.removal.push(item());
                            }
                        }
                        "option" if stone.is_some() => {
                            if let Some(s) = stone.as_mut() {
                                s.options.push(xml::attr_i32(e, "id").unwrap_or(0));
                            }
                        }
                        "option" => {
                            let option = EnsoulOption {
                                id: xml::attr_i32(e, "id").unwrap_or(0),
                                name: xml::attr_str(e, "name").unwrap_or_default(),
                                desc: xml::attr_str(e, "desc").unwrap_or_default(),
                                skill_id: xml::attr_i32(e, "skillId").unwrap_or(0),
                                skill_level: xml::attr_i32(e, "skillLevel").unwrap_or(0),
                            };
                            self.options.insert(option.id, option);
                        }
                        "stone" => {
                            let s = EnsoulStone {
                                id: xml::attr_i32(e, "id").unwrap_or(0),
                                slot_type: xml::attr_i32(e, "slotType").unwrap_or(0),
                                options: Vec::new(),
                            };
                            // A self-closing `<stone/>` has no children and no
                            // end tag to file it on.
                            if self_closing {
                                self.stones.insert(s.id, s);
                            } else {
                                stone = Some(s);
                            }
                        }
                        _ => {}
                    }
                }
                Event::End(e) => match e.name().as_ref() {
                    // Java files the fee from `parseFee`, i.e. on each
                    // `first`/`secondary`/`third` child, with a `put` that
                    // replaces whatever the stone held. So a block with none of
                    // those is never filed, and a second block for the same
                    // stone replaces the first wholesale. The shipped file has
                    // neither: 70 blocks, 70 distinct stones, each with a
                    // filling fee.
                    "fee" => {
                        if let Some((stone_id, f, true)) = fee.take() {
                            self.fees.insert(stone_id, f);
                        }
                    }
                    "stone" => {
                        if let Some(s) = stone.take() {
                            self.stones.insert(s.id, s);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// Java `getEnsoulFee(stoneId, index)`. `None` for a stone with no fee block
    /// and for an index the block leaves empty.
    ///
    /// Java indexes a three-slot array, so any index past 2 throws. Callers
    /// that can reach one have to decide what that exception means at their
    /// site; here it is just `None`.
    pub fn ensoul_fee(&self, stone_id: i32, index: usize) -> Option<(i32, i64)> {
        self.fees
            .get(&stone_id)?
            .ensoul
            .get(index)
            .copied()
            .flatten()
    }

    /// Whether the stone has a fee block at all — the case where Java's
    /// `getEnsoulFee` indexes the array (and so can throw) rather than
    /// returning `null`.
    pub fn has_fee_block(&self, stone_id: i32) -> bool {
        self.fees.contains_key(&stone_id)
    }

    /// Java `getResoulFee(stoneId, index)` — the cost of replacing a filled slot.
    pub fn resoul_fee(&self, stone_id: i32, index: usize) -> Option<(i32, i64)> {
        self.fees
            .get(&stone_id)?
            .resoul
            .get(index)
            .copied()
            .flatten()
    }

    /// Java `getRemovalFee(stoneId)`.
    pub fn removal_fee(&self, stone_id: i32) -> &[(i32, i64)] {
        self.fees
            .get(&stone_id)
            .map_or(&[], |f| f.removal.as_slice())
    }

    /// Java `getOption(id)`.
    pub fn option(&self, id: i32) -> Option<&EnsoulOption> {
        self.options.get(&id)
    }

    /// Java `getStone(id)`.
    pub fn stone(&self, id: i32) -> Option<&EnsoulStone> {
        self.stones.get(&id)
    }

    /// Java `getStone(type, optionId)` — the first stone of `slot_type` that
    /// lists `option_id`, 0 when none does.
    ///
    /// Java walks a `HashMap`, so when several stones list the same option the
    /// one returned is whichever the hash order meets first. The port takes the
    /// lowest stone id, which is at least the same answer on every run.
    pub fn stone_for_option(&self, slot_type: i32, option_id: i32) -> i32 {
        self.stones
            .values()
            .filter(|s| s.slot_type == slot_type && s.options.contains(&option_id))
            .map(|s| s.id)
            .min()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist() -> EnsoulData {
        EnsoulData::load_from(crate::data::DIST_GAME)
    }

    #[test]
    fn the_dist_loads_every_option_stone_and_fee() {
        let d = dist();
        assert_eq!(d.options.len(), 960);
        assert_eq!(d.stones.len(), 265);
        assert_eq!(d.fees.len(), 70);

        let health = d.option(1101).unwrap();
        assert_eq!((health.skill_id, health.skill_level), (82000, 1));
        let stone = d.stone(95783).unwrap();
        assert_eq!(stone.slot_type, 1);
        assert_eq!(stone.options[..3], [1101, 1151, 1201]);
        assert_eq!(d.stone_for_option(1, 1101), 95783);
        assert_eq!(d.stone_for_option(2, 1101), 0, "wrong slot type");
    }

    /// Fees are per stone (`<fee stoneId>`): a regular crystal fills the two
    /// regular indexes, a rare (special-slot) one only index 2, and each
    /// carries its own extraction fee.
    #[test]
    fn fees_are_keyed_by_stone() {
        let d = dist();
        assert_eq!(d.ensoul_fee(95783, 0), Some((57, 11000)));
        assert_eq!(d.ensoul_fee(95783, 1), Some((57, 22000)));
        assert_eq!(d.ensoul_fee(95783, 2), None);
        assert_eq!(d.resoul_fee(95783, 0), Some((57, 22000)));
        assert_eq!(d.removal_fee(95783), &[(57, 11000)]);

        assert_eq!(d.ensoul_fee(95803, 0), None);
        assert_eq!(d.ensoul_fee(95803, 2), Some((2132, 2)));
        assert_eq!(d.resoul_fee(95803, 2), Some((2132, 2)));
        assert_eq!(d.removal_fee(95803), &[(57, 440000)]);

        assert!(!d.has_fee_block(57), "not a stone");
        assert_eq!(d.ensoul_fee(95783, 3), None, "past the array");
    }
}
