//! Port of `data/xml/PetDataTable` + `model/actor/templates/PetData` (G29):
//! the pet templates in `dist/game/data/stats/pets/*.xml` (56 files).
//!
//! A pet is bound to the **collar item** that summons it (`itemId`), and its
//! stats come from this table rather than the NPC template — which is why the
//! loader has to exist before a pet can be summoned at all.
//!
//! Scoped to what summoning and feeding need: the item→npc binding, the food
//! item, the hunger limit, and the per-level `max_meal` (the pet's food
//! capacity). The per-level combat stats (`org_pattack`, `org_hp`, …) are
//! parsed into the level table but not yet consumed — the NPC template's own
//! stats stand in until pet levelling lands.

use crate::data::xml;
use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

const PETS_DIR: &str = "data/stats/pets";

/// One pet level's row (Java `PetData.PetLevelData`), narrowed to the fields
/// the port reads today.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PetLevel {
    /// `max_meal` — the pet's food bar capacity at this level.
    pub max_meal: i32,
    /// `consume_meal_in_normal` / `_in_battle` — food burned per feed tick.
    pub consume_meal_in_normal: i32,
    pub consume_meal_in_battle: i32,
    /// Cumulative experience required to *be* this level.
    pub exp: i64,
    /// `get_exp_type` — the share of the owner's exp/sp the **owner keeps**,
    /// as a percentage. The pet receives `100 - this`. Defaults to 100 (the
    /// pet gets nothing) so an unparsed species can't silently drain its
    /// owner's exp.
    pub owner_exp_taken: i32,

    /// The per-level combat bases. A pet does **not** use its NPC template's
    /// stats: Java's finalizers substitute these as the base value and then run
    /// the *same* bonus math (`MaxHpFinalizer`, `PDefenseFinalizer`,
    /// `IStatFunction.calcWeaponBaseValue`, …). Without them a levelled pet's
    /// level number moved but it never got stronger.
    pub p_atk: f64,
    pub m_atk: f64,
    pub p_def: f64,
    pub m_def: f64,
    pub max_hp: f64,
    pub max_mp: f64,
    pub regen_hp: f64,
    pub regen_mp: f64,
    /// `speed_on_ride` — the *rider's* speeds while mounted on this creature
    /// (Java `PetLevelData.getSpeedOnRide`, substituted as the base value in
    /// `SpeedFinalizer.getBaseSpeed`). The XML also carries `slowFly`/`fastFly`,
    /// but nothing reads them: `CreatureStat.getMoveSpeed` has no flying branch
    /// and the fly shorts in UserInfo/CharInfo echo the run/walk speeds.
    pub ride_walk_spd: f64,
    pub ride_run_spd: f64,
    pub ride_slow_swim_spd: f64,
    pub ride_fast_swim_spd: f64,
    /// `soulshot_count` / `spiritshot_count` — how many of the **owner's**
    /// Beast shots one of this pet's swings consumes (Java
    /// `Pet.getSoulShotsPerHit`). Grows with level, so a high-level pet is
    /// markedly more expensive to keep shotted.
    pub soulshot_count: i32,
    pub spiritshot_count: i32,
}

/// Java `PetData.PetSkillLearn` — one `<skills><skill/>` row.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct PetSkillLearn {
    pub skill_id: i32,
    /// `skillLevel="0"` is the **auto-scaling** marker: the level is derived
    /// from the pet's own level instead of being fixed. See
    /// [`PetTemplate::available_level`].
    pub skill_level: i32,
    /// The pet level at which this row becomes usable.
    pub min_level: i32,
}

/// Port of `model/actor/templates/PetData` — one pet species.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PetTemplate {
    pub npc_id: i32,
    /// The collar item that summons this pet. The pet's saved row is keyed by
    /// the *object id* of one such item, which is how two collars of the same
    /// kind stay two different pets.
    pub item_id: i32,
    /// The food item this pet eats (`PetFood` handler checks it).
    pub food_item_id: i32,
    /// Below this percentage of `max_meal` the pet is "hungry" and loses its
    /// buffs / refuses to act in Java.
    pub hungry_limit: i32,
    /// Inventory weight limit.
    pub load: i32,
    /// Essence `type`: the pet type `PetSummonInfo` reports, 0 when absent.
    /// It also keys `PetAcquireList` and `PetExtractData`.
    pub pet_type: i32,
    /// Essence `index`: which species of the collar's line this is, stored
    /// in `pet_evolves` so an evolved collar summons the same one again.
    pub index: i32,
    /// Essence `evolveLevel`: 0 `None`, 1 `First`, 2 `Second`; -1 when the
    /// file has none (Java's `null`, which matches no evolve lookup).
    pub evolve_level: i32,
    /// Per-level rows, indexed by level.
    pub levels: HashMap<i32, PetLevel>,
    /// `<skills>` — what this species can be ordered to cast from the pet
    /// window (`handlers/playeractions/PetSkillUse`). 47 of the 56 files
    /// declare one; the Baby Buffalo's pair (4717/4718) is the auto-heal.
    pub skills: Vec<PetSkillLearn>,
}

impl PetTemplate {
    /// The food capacity at `level`, falling back to the highest level defined
    /// below it (Java clamps to the table's bounds).
    pub fn max_meal(&self, level: i32) -> i32 {
        self.levels
            .get(&level)
            .map(|l| l.max_meal)
            .unwrap_or_else(|| {
                self.levels
                    .iter()
                    .filter(|(l, _)| **l <= level)
                    .max_by_key(|(l, _)| **l)
                    .map(|(_, r)| r.max_meal)
                    .unwrap_or(0)
            })
    }

    /// Java `PetDataTable.getPetMinLevel` — the lowest level this species has a
    /// row for. A restored pet's level is clamped up to it, so a row written
    /// under an older datapack can't drop the pet below the table's floor and
    /// leave every per-level lookup falling off the bottom.
    pub fn min_level(&self) -> i32 {
        self.levels.keys().copied().min().unwrap_or(1)
    }

    /// Cumulative experience required to *be* `level` — Java
    /// `PetLevelData.getPetMaxExp`, used as a floor when restoring so a pet
    /// never delevels because the exp curve was retuned under it.
    pub fn exp_for_level(&self, level: i32) -> i64 {
        self.levels.get(&level).map(|l| l.exp).unwrap_or(0)
    }

    /// Java `PetData.getAvailableLevel(skillId, petLvl)` — which level of
    /// `skill_id` this pet may cast, or 0 for "not this pet's skill".
    ///
    /// Two shapes live in the same table. A row with a **fixed** `skillLevel`
    /// applies once the pet reaches its `minLevel`, and the highest such row
    /// wins. A row with `skillLevel="0"` scales off the pet's own level on the
    /// same curve the buff/heal families use elsewhere — `lvl/10` below 70,
    /// then one level per 5 — and short-circuits the scan, which is why an
    /// auto-scaling row and a fixed row for the same skill do not mix.
    ///
    /// `max_skill_level` is Java's `SkillData.getMaxLevel(skillId)`, passed in
    /// rather than looked up so this loader stays free of `SkillData`: the
    /// formula overshoots for skills with fewer than 12 levels ("formula usable
    /// for skill that have 10 or more skill levels") and Java clamps it.
    ///
    /// The trailing `found && lvl == 0 → 1` is Java's: a row exists but the
    /// pet is below every `minLevel`, and it still gets level 1.
    pub fn available_level(&self, skill_id: i32, pet_level: i32, max_skill_level: i32) -> i32 {
        let mut lvl = 0;
        let mut found = false;
        for row in self.skills.iter().filter(|s| s.skill_id == skill_id) {
            found = true;
            if row.skill_level == 0 {
                lvl = if pet_level < 70 {
                    (pet_level / 10).max(1)
                } else {
                    7 + ((pet_level - 70) / 5)
                };
                if lvl > max_skill_level {
                    lvl = max_skill_level;
                }
                break;
            } else if row.min_level <= pet_level && row.skill_level > lvl {
                lvl = row.skill_level;
            }
        }
        if found && lvl == 0 { 1 } else { lvl }
    }

    /// Java `PetDataTable.getPetLevelData(petId, petLevel)`: the exact row,
    /// clamped down to the table's top row when `level` is past it (a level-80
    /// lord on the wyvern's 111-row table). Below the table's floor Java
    /// returns null and the caller keeps its own base — so `None` here.
    pub fn level_row(&self, level: i32) -> Option<&PetLevel> {
        self.levels.get(&level).or_else(|| {
            let top = self.levels.keys().copied().max()?;
            if level > top {
                self.levels.get(&top)
            } else {
                None
            }
        })
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PetData {
    by_npc: HashMap<i32, PetTemplate>,
    /// `getPetDataByItemId`: the first species of each collar in `order`.
    by_item: HashMap<i32, i32>,
    /// The npc ids in Java's `HashMap<Integer, PetData>` iteration order,
    /// which every "first match" lookup walks.
    order: Vec<i32>,
}

/// `HashMap<Integer, V>` iteration order for `ids`: by bucket, ties by id.
/// Within a bucket Java keeps insertion (file) order; ascending id stands in
/// for it.
pub(crate) fn java_hash_order(mut ids: Vec<i32>) -> Vec<i32> {
    ids.sort_unstable();
    java_hash_insertion_order(ids)
}

/// `HashMap<Integer, V>` iteration order for keys put in the order given:
/// by bucket (`HashMap.hash` — the id with its high half folded into the low
/// — masked to the table size the entries grow it to), then insertion order.
pub(crate) fn java_hash_insertion_order(mut ids: Vec<i32>) -> Vec<i32> {
    let mut cap = 16usize;
    while ids.len() * 4 > cap * 3 {
        cap *= 2;
    }
    let mask = cap as i32 - 1;
    ids.sort_by_key(|&id| (id ^ ((id as u32) >> 16) as i32) & mask);
    ids
}

impl PetData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_npc: HashMap<i32, PetTemplate> = HashMap::new();
        for path in crate::data::xml::xml_files_in(format!("{file_path}{PETS_DIR}")) {
            if let Ok(content) = std::fs::read_to_string(&path) {
                parse_str(&content, &mut by_npc);
            }
        }
        info!("PetData: Loaded {} pet templates.", by_npc.len());
        let mut data = Self {
            by_npc,
            ..Self::default()
        };
        data.reindex();
        data
    }

    fn reindex(&mut self) {
        self.order = java_hash_order(self.by_npc.keys().copied().collect());
        self.by_item.clear();
        for npc_id in &self.order {
            let item_id = self.by_npc[npc_id].item_id;
            if item_id > 0 {
                self.by_item.entry(item_id).or_insert(*npc_id);
            }
        }
    }

    fn in_order(&self) -> impl Iterator<Item = &PetTemplate> {
        self.order.iter().filter_map(|id| self.by_npc.get(id))
    }

    /// `getPetDataByEvolve(itemId, evolveLevel)`: the first species of the
    /// collar at that evolve level.
    pub fn by_evolve(&self, item_id: i32, evolve_level: i32) -> Option<&PetTemplate> {
        self.in_order()
            .find(|t| t.item_id == item_id && t.evolve_level == evolve_level)
    }

    /// `getPetDataByEvolve(itemId, evolveLevel, index)`.
    pub fn by_evolve_index(
        &self,
        item_id: i32,
        evolve_level: i32,
        index: i32,
    ) -> Option<&PetTemplate> {
        self.in_order()
            .find(|t| t.item_id == item_id && t.evolve_level == evolve_level && t.index == index)
    }

    /// `getPetDatasByEvolve`: every species of the collar at that level.
    pub fn all_by_evolve(&self, item_id: i32, evolve_level: i32) -> Vec<&PetTemplate> {
        self.in_order()
            .filter(|t| t.item_id == item_id && t.evolve_level == evolve_level)
            .collect()
    }

    /// `getTypeByIndex`: the first species of that index's type, 0 for none.
    pub fn type_by_index(&self, index: i32) -> i32 {
        self.in_order()
            .find(|t| t.index == index)
            .map_or(0, |t| t.pet_type)
    }

    pub fn get(&self, npc_id: i32) -> Option<&PetTemplate> {
        self.by_npc.get(&npc_id)
    }

    /// Java `PetDataTable.getPetDataByItemId` — the collar → pet lookup.
    pub fn by_item_id(&self, item_id: i32) -> Option<&PetTemplate> {
        self.by_item
            .get(&item_id)
            .and_then(|npc| self.by_npc.get(npc))
    }

    /// Whether this item is a pet collar at all.
    pub fn is_pet_collar(&self, item_id: i32) -> bool {
        self.by_item.contains_key(&item_id)
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, t: PetTemplate) {
        self.by_npc.insert(t.npc_id, t);
        self.reindex();
    }

    pub fn len(&self) -> usize {
        self.by_npc.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_npc.is_empty()
    }
}

fn parse_str(content: &str, by_npc: &mut HashMap<i32, PetTemplate>) {
    let mut cur: Option<PetTemplate> = None;
    let mut cur_level: i32 = 0;
    let mut in_stats = false;

    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name().as_ref().to_owned();
                match name.as_str() {
                    "pet" => {
                        let mut t = PetTemplate {
                            evolve_level: -1,
                            ..PetTemplate::default()
                        };
                        for a in e.attributes().flatten() {
                            let v = a.value.parse::<i32>().unwrap_or(0);
                            match a.key.as_ref() {
                                "id" => t.npc_id = v,
                                "itemId" => t.item_id = v,
                                "type" => t.pet_type = v,
                                "index" => t.index = v,
                                "evolveLevel" => {
                                    t.evolve_level = match a.value.as_ref() {
                                        "None" => 0,
                                        "First" => 1,
                                        "Second" => 2,
                                        _ => -1,
                                    }
                                }
                                _ => {}
                            }
                        }
                        cur = Some(t);
                    }
                    "stats" => in_stats = true,
                    // `<skills><skill minLevel= skillId= skillLevel=/></skills>`
                    // — a sibling of `<stats>`, not a child, so it needs no
                    // `in_stats` guard. The element name is `skill`, which
                    // nothing else in a pet file uses.
                    "skill" => {
                        let mut row = PetSkillLearn::default();
                        for a in e.attributes().flatten() {
                            let v = a.value.parse::<i32>().unwrap_or(0);
                            match a.key.as_ref() {
                                "skillId" => row.skill_id = v,
                                "skillLevel" => row.skill_level = v,
                                "minLevel" => row.min_level = v,
                                _ => {}
                            }
                        }
                        if let Some(t) = cur.as_mut()
                            && row.skill_id != 0
                        {
                            t.skills.push(row);
                        }
                    }
                    "stat" => {
                        cur_level = e
                            .attributes()
                            .flatten()
                            .find(|a| a.key.as_ref() == "level")
                            .and_then(|a| a.value.parse().ok())
                            .unwrap_or(0);
                        if let Some(t) = cur.as_mut() {
                            t.levels.entry(cur_level).or_default();
                        }
                    }
                    "set" => {
                        let mut key = String::new();
                        let mut val = String::new();
                        // `speed_on_ride` is the one `<set>` whose payload is
                        // extra attributes rather than `val` (Java parses
                        // walk/run/slowSwim/fastSwim/slowFly/fastFly off it).
                        let mut ride = [0.0f64; 4];
                        for a in e.attributes().flatten() {
                            match a.key.as_ref() {
                                "name" => key = a.value.into_owned(),
                                "val" => val = a.value.into_owned(),
                                k @ ("walk" | "run" | "slowSwim" | "fastSwim") => {
                                    let idx = match k {
                                        "walk" => 0,
                                        "run" => 1,
                                        "slowSwim" => 2,
                                        _ => 3,
                                    };
                                    ride[idx] = a.value.parse().unwrap_or(0.0);
                                }
                                _ => {}
                            }
                        }
                        let Some(t) = cur.as_mut() else { continue };
                        // Outside `<stats>` the sets are species-wide; inside
                        // they belong to the level being built.
                        if !in_stats {
                            match key.as_str() {
                                "food" => t.food_item_id = val.parse().unwrap_or(0),
                                "hungry_limit" => t.hungry_limit = val.parse().unwrap_or(0),
                                "load" => t.load = val.parse().unwrap_or(0),
                                _ => {}
                            }
                        } else if let Some(row) = t.levels.get_mut(&cur_level) {
                            match key.as_str() {
                                "max_meal" => row.max_meal = val.parse().unwrap_or(0),
                                // Java `PetLevelData._ownerExpTaken = set.getInt("get_exp_type")`
                                // — the **owner's** percentage share; the pet
                                // takes the remainder. 73 on most species.
                                "get_exp_type" => row.owner_exp_taken = val.parse().unwrap_or(100),
                                "org_pattack" => row.p_atk = val.parse().unwrap_or(0.0),
                                "org_mattack" => row.m_atk = val.parse().unwrap_or(0.0),
                                "org_pdefend" => row.p_def = val.parse().unwrap_or(0.0),
                                "org_mdefend" => row.m_def = val.parse().unwrap_or(0.0),
                                "org_hp" => row.max_hp = val.parse().unwrap_or(0.0),
                                "org_mp" => row.max_mp = val.parse().unwrap_or(0.0),
                                "org_hp_regen" => row.regen_hp = val.parse().unwrap_or(0.0),
                                "soulshot_count" => row.soulshot_count = val.parse().unwrap_or(0),
                                "spiritshot_count" => {
                                    row.spiritshot_count = val.parse().unwrap_or(0)
                                }
                                "org_mp_regen" => row.regen_mp = val.parse().unwrap_or(0.0),
                                "consume_meal_in_normal" => {
                                    row.consume_meal_in_normal = val.parse().unwrap_or(0)
                                }
                                "consume_meal_in_battle" => {
                                    row.consume_meal_in_battle = val.parse().unwrap_or(0)
                                }
                                "exp" => row.exp = val.parse().unwrap_or(0),
                                "speed_on_ride" => {
                                    row.ride_walk_spd = ride[0];
                                    row.ride_run_spd = ride[1];
                                    row.ride_slow_swim_spd = ride[2];
                                    row.ride_fast_swim_spd = ride[3];
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "stats" => in_stats = false,
                "pet" => {
                    if let Some(t) = cur.take()
                        && t.npc_id > 0
                    {
                        by_npc.insert(t.npc_id, t);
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
    use crate::data::dist;

    /// The Essence lookups walk Java's `HashMap` order: 54 templates make a
    /// 128-bucket table, so 16128 (bucket 0) comes before 16125 (bucket 125)
    /// and is `getPetDataByItemId(103576)`.
    #[test]
    fn essence_lookups_follow_java_hash_order() {
        let d = super::PetData::load_from(crate::data::DIST_GAME);
        assert_eq!(d.by_item_id(103576).map(|t| t.npc_id), Some(16128));
        assert_eq!(d.by_evolve(98829, 0).map(|t| t.npc_id), Some(16109));
        assert_eq!(
            d.by_evolve_index(93962, 1, 15).map(|t| t.npc_id),
            Some(16085)
        );
        let first: Vec<i32> = d.all_by_evolve(93960, 1).iter().map(|t| t.npc_id).collect();
        assert_eq!(first, vec![16105, 16106]);
        let wyvern = d.get(15955).unwrap();
        assert_eq!((wyvern.index, wyvern.evolve_level), (99, -1));
    }

    /// The whole dist loads, and the Wolf (the starter pet) reads back the
    /// values its XML declares.
    #[test]
    fn real_dist_pets_load() {
        let d = dist::pets();
        assert!(
            d.len() >= 50,
            "56 pet files ship on this dist, got {}",
            d.len()
        );

        let wolf = d.get(12077).expect("Wolf 12077 loads");
        assert_eq!(wolf.item_id, 2375, "summoned by the Wolf Collar");
        assert_eq!(wolf.food_item_id, 2515, "eats Pet Food");
        assert_eq!(wolf.hungry_limit, 55);

        // The per-level combat stats (slice 13) — a pet's real bases, which
        // the finalizers substitute for the NPC template's. Fixtures can't
        // catch a parse-arm slip here, so read the shipped Wolf.
        let l1 = wolf.levels.get(&1).expect("Wolf level 1");
        assert!(
            (l1.p_atk - 2.118_644_068).abs() < 1e-6,
            "org_pattack: {}",
            l1.p_atk
        );
        assert!(
            (l1.m_atk - 1.446_759_259).abs() < 1e-6,
            "org_mattack: {}",
            l1.m_atk
        );
        assert!(
            (l1.p_def - 11.111_111_11).abs() < 1e-6,
            "org_pdefend: {}",
            l1.p_def
        );
        assert!((l1.max_hp - 19.873).abs() < 1e-6, "org_hp: {}", l1.max_hp);
        assert_eq!(l1.max_mp, 20.0, "org_mp");
        assert_eq!(l1.regen_hp, 2.0, "org_hp_regen");
        assert!(
            (l1.regen_mp - 0.9).abs() < 1e-9,
            "org_mp_regen: {}",
            l1.regen_mp
        );
        assert_eq!(l1.soulshot_count, 1, "soulshot_count");
        assert_eq!(l1.spiritshot_count, 1, "spiritshot_count");
        assert_eq!(
            l1.owner_exp_taken, 73,
            "get_exp_type is the owner's percentage share"
        );

        // Growth is the whole point: a higher level must be strictly stronger.
        let top = wolf.levels.keys().copied().max().expect("levels");
        let ltop = wolf.levels.get(&top).unwrap();
        assert!(
            ltop.p_atk > l1.p_atk,
            "p.atk grows with level ({} → {})",
            l1.p_atk,
            ltop.p_atk
        );
        assert!(
            ltop.max_hp > l1.max_hp,
            "HP grows with level ({} → {})",
            l1.max_hp,
            ltop.max_hp
        );
        assert!(
            ltop.regen_hp > l1.regen_hp,
            "regen grows with level ({} → {})",
            l1.regen_hp,
            ltop.regen_hp
        );
        assert!(
            ltop.soulshot_count > l1.soulshot_count,
            "shot cost grows with level ({} → {})",
            l1.soulshot_count,
            ltop.soulshot_count
        );
        assert_eq!(wolf.max_meal(1), 248, "level 1 food capacity");

        // The collar lookup is what `SummonPet` uses.
        assert_eq!(d.by_item_id(2375).map(|t| t.npc_id), Some(12077));
        assert!(d.is_pet_collar(2375));
        assert!(!d.is_pet_collar(57), "adena is not a collar");
    }

    /// Species-wide `<set>`s and per-level ones live in the same element name,
    /// separated only by being inside `<stats>` — the parser must not mix them.
    #[test]
    fn species_and_level_sets_do_not_bleed_into_each_other() {
        let d = dist::pets();
        let wolf = d.get(12077).unwrap();
        assert!(wolf.levels.len() > 1, "several levels parsed");
        // `food` is species-wide and must not have landed in a level row.
        assert!(
            wolf.levels.values().all(|l| l.max_meal > 0),
            "every level got its own max_meal"
        );
    }

    /// The wyvern's `speed_on_ride` attributes are what make a mounted lord
    /// move at the mount's pace instead of the class template's, and the
    /// level lookup must clamp past the table's top (Java `getPetLevelData`).
    #[test]
    fn wyvern_ride_speeds_parse() {
        let d = dist::pets();
        let wyvern = d.get(15955).expect("wyvern 15955 loads");
        let row = wyvern.level_row(1).expect("level 1 row");
        assert_eq!(row.ride_run_spd, 300.0);
        assert_eq!(row.ride_walk_spd, 300.0);
        assert_eq!(row.ride_fast_swim_spd, 190.0);
        assert_eq!(row.ride_slow_swim_spd, 190.0);
        let top = wyvern.levels.keys().copied().max().unwrap();
        assert!(
            wyvern.level_row(top + 40).is_some(),
            "past the table, the top row answers"
        );
        assert!(
            wyvern.level_row(0).is_none(),
            "below the floor Java returns null (caller keeps its base)"
        );
    }

    /// `max_meal` falls back to the highest level at or below the one asked
    /// for, so an out-of-table level still answers.
    #[test]
    fn max_meal_clamps_to_the_table() {
        let d = dist::pets();
        let wolf = d.get(12077).unwrap();
        let top = wolf.levels.keys().copied().max().unwrap();
        assert_eq!(
            wolf.max_meal(top + 50),
            wolf.max_meal(top),
            "past the table, use its top row"
        );
    }

    /// `<skills>` reaches the template, and `available_level` reproduces both
    /// shapes Java's `getAvailableLevel` handles. The Baby Buffalo is the
    /// auto-scaling case (`skillLevel="0"`), which is also what makes its
    /// heal-trick pair castable at all.
    #[test]
    fn real_dist_pet_skills_load_and_scale() {
        let d = dist::pets();
        let buffalo = d.get(12780).expect("Baby Buffalo 12780 loads");
        assert!(
            buffalo.skills.iter().any(|s| s.skill_id == 4717),
            "Heal Trick is declared"
        );
        assert!(
            buffalo.skills.iter().any(|s| s.skill_id == 4718),
            "Greater Heal Trick too"
        );
        assert!(
            buffalo.skills.iter().all(|s| s.skill_level == 0),
            "both auto-scale off the pet's level"
        );

        // `skillLevel="0"` → lvl/10 below 70, floored at 1, then 7 + (lvl-70)/5.
        // 12 is the real `getMaxLevel(4717)` on this dist, and the clamp is
        // what keeps the formula from overshooting it.
        assert_eq!(buffalo.available_level(4717, 5, 12), 1, "floored at 1");
        assert_eq!(buffalo.available_level(4717, 40, 12), 4);
        assert_eq!(buffalo.available_level(4717, 75, 12), 8);
        assert_eq!(buffalo.available_level(4717, 99, 12), 12, "12 is its top");
        // And the clamp bites when the skill has fewer levels than the formula
        // assumes — Java's "formula usable for skill that have 10 or more skill
        // levels" caveat.
        assert_eq!(
            buffalo.available_level(4717, 99, 3),
            3,
            "clamped to the skill's own max"
        );
        assert_eq!(
            buffalo.available_level(1234, 40, 12),
            0,
            "not this pet's skill"
        );

        // The fixed-level shape: a `skillLevel` with a `minLevel` gate.
        let fixed = d
            .by_npc
            .values()
            .find(|t| t.skills.iter().any(|s| s.skill_level > 0))
            .expect("some species declares a fixed-level skill");
        let row = fixed.skills.iter().find(|s| s.skill_level > 0).unwrap();
        assert_eq!(
            fixed.available_level(row.skill_id, row.min_level - 1, 99),
            1,
            "below its minLevel the row still answers 1 (Java's `found` tail)"
        );
        assert_eq!(
            fixed.available_level(row.skill_id, row.min_level, 99),
            row.skill_level
        );
    }
}
