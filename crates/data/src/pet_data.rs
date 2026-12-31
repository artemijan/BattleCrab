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

use crate::xml;
use commons::util::{parse_list, push_unique};
use rustc_hash::FxHashMap;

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
    /// The food items this pet eats (Java `PetData.getFood()`, the `food` set
    /// split on `;`). Empty for the species that declare none. Held in the
    /// order Java's `FxHashSet<Integer>` iterates, because `Pet.FeedTask` eats
    /// the first of them it finds in the pet's bag.
    pub food: Vec<i32>,
    /// Below this percentage of `max_meal` the pet is "hungry" and loses its
    /// buffs / refuses to act in Java.
    pub hungry_limit: i32,
    /// Inventory weight limit.
    pub load: i32,
    /// `sync_level` — the pet's level follows its owner's (Java
    /// `PetData.isSynchLevel`), at summon and whenever the owner's changes.
    #[serde(default)]
    pub sync_level: bool,
    /// Per-level rows, indexed by level.
    pub levels: FxHashMap<i32, PetLevel>,
    /// `<skills>` — what this species can be ordered to cast from the pet
    /// window (`handlers/playeractions/PetSkillUse`). 47 of the 56 files
    /// declare one; the Baby Buffalo's pair (4717/4718) is the auto-heal.
    pub skills: Vec<PetSkillLearn>,
}

impl PetTemplate {
    /// The food capacity at `level`, falling back to the highest level defined
    /// below it (Java clamps to the table's bounds).
    #[must_use]
    pub fn max_meal(&self, level: i32) -> i32 {
        self.levels.get(&level).map_or_else(
            || {
                self.levels
                    .iter()
                    .filter(|(l, _)| **l <= level)
                    .max_by_key(|(l, _)| **l)
                    .map_or(0, |(_, r)| r.max_meal)
            },
            |l| l.max_meal,
        )
    }

    /// Java `PetDataTable.getPetMinLevel` — the lowest level this species has a
    /// row for. A restored pet's level is clamped up to it, so a row written
    /// under an older datapack can't drop the pet below the table's floor and
    /// leave every per-level lookup falling off the bottom.
    #[must_use]
    pub fn min_level(&self) -> i32 {
        self.levels.keys().copied().min().unwrap_or(1)
    }

    /// Java `PetData.getMaxLevel` — the highest level this species has a row
    /// for.
    #[must_use]
    pub fn max_level(&self) -> i32 {
        self.levels.keys().copied().max().unwrap_or(1)
    }

    /// The level a level-synced pet takes beside an owner of `owner_level`:
    /// `Math.min(getMaxLevel(), owner.getLevel())`, held to the rows this
    /// species has (Java leaves a pet under its first row with no stats).
    #[must_use]
    pub fn synced_level(&self, owner_level: i32) -> i32 {
        owner_level.min(self.max_level()).max(self.min_level())
    }

    /// Cumulative experience required to *be* `level` — Java
    /// `PetLevelData.getPetMaxExp`, used as a floor when restoring so a pet
    /// never delevels because the exp curve was retuned under it.
    #[must_use]
    pub fn exp_for_level(&self, level: i32) -> i64 {
        self.levels.get(&level).map_or(0, |l| l.exp)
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
    #[must_use]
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
    #[must_use]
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
    by_npc: FxHashMap<i32, PetTemplate>,
    /// `getPetDataByItemId` — the lookup `SummonPet` uses.
    by_item: FxHashMap<i32, i32>,
}

impl PetData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_npc: FxHashMap<i32, PetTemplate> = FxHashMap::default();
        let mut by_item: FxHashMap<i32, i32> = FxHashMap::default();
        {
            for path in xml::xml_files_in(format!("{file_path}{PETS_DIR}")) {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    parse_str(&content, &mut by_npc, &mut by_item);
                }
            }
        }
        info!("PetData: Loaded {} pet templates.", by_npc.len());
        Self { by_npc, by_item }
    }

    #[must_use]
    pub fn get(&self, npc_id: i32) -> Option<&PetTemplate> {
        self.by_npc.get(&npc_id)
    }

    /// Java `PetDataTable.getPetDataByItemId` — the collar → pet lookup.
    #[must_use]
    pub fn by_item_id(&self, item_id: i32) -> Option<&PetTemplate> {
        let npc = self.by_item.get(&item_id)?;
        self.by_npc.get(npc)
    }

    /// Whether this item is a pet collar at all.
    #[must_use]
    pub fn is_pet_collar(&self, item_id: i32) -> bool {
        self.by_item.contains_key(&item_id)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, t: PetTemplate) {
        self.by_item.insert(t.item_id, t.npc_id);
        self.by_npc.insert(t.npc_id, t);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_npc.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_npc.is_empty()
    }
}

/// `StatSet.getFloat`: the per-level combat bases are Java `float`s, widened
/// to `double` where the finalizers read them, so the value carries the
/// float's rounding (`0.9` reads back as `0.899999976…`).
fn java_float(val: &str) -> f64 {
    val.parse::<f32>().map_or(0.0, f64::from)
}

fn parse_str(
    content: &str,
    by_npc: &mut FxHashMap<i32, PetTemplate>,
    by_item: &mut FxHashMap<i32, i32>,
) {
    let mut cur: Option<PetTemplate> = None;
    let mut cur_level: i32 = 0;
    let mut in_stats = false;

    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name().as_ref().to_owned();
                match name.as_str() {
                    "pet" => {
                        // Java `PetData`'s field defaults: `_load = 20000`,
                        // `_hungryLimit = 1` (31 species set no `hungry_limit`).
                        let mut t = PetTemplate {
                            load: 20_000,
                            hungry_limit: 1,
                            ..PetTemplate::default()
                        };
                        for a in e.attributes().flatten() {
                            let v = a.value.parse::<i32>().unwrap_or(0);
                            match a.key.as_ref() {
                                "id" => t.npc_id = v,
                                "itemId" => t.item_id = v,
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
                                // `for (String foodId : val.split(";")) data.addFood(...)`.
                                // Java's set is a `FxHashSet<Integer>` at its
                                // default 16 buckets, which iterates by
                                // `hash & 15` and then by insertion; the stable
                                // sort reproduces that order.
                                "food" => {
                                    for id in parse_list::<i32, Vec<_>>(&val, ';') {
                                        push_unique(&mut t.food, id);
                                    }
                                    t.food.sort_by_key(|&id| (id ^ (id >> 16)) & 15);
                                }
                                "hungry_limit" => t.hungry_limit = val.parse().unwrap_or(0),
                                "load" => t.load = val.parse().unwrap_or(0),
                                "sync_level" => t.sync_level = val.parse() == Ok(1),
                                _ => {}
                            }
                        } else if let Some(row) = t.levels.get_mut(&cur_level) {
                            match key.as_str() {
                                "max_meal" => row.max_meal = val.parse().unwrap_or(0),
                                // Java `PetLevelData._ownerExpTaken = set.getInt("get_exp_type")`
                                // — the **owner's** percentage share; the pet
                                // takes the remainder. 73 on most species.
                                "get_exp_type" => row.owner_exp_taken = val.parse().unwrap_or(100),
                                "org_pattack" => row.p_atk = java_float(&val),
                                "org_mattack" => row.m_atk = java_float(&val),
                                "org_pdefend" => row.p_def = java_float(&val),
                                "org_mdefend" => row.m_def = java_float(&val),
                                "org_hp" => row.max_hp = java_float(&val),
                                "org_mp" => row.max_mp = java_float(&val),
                                "org_hp_regen" => row.regen_hp = java_float(&val),
                                "soulshot_count" => row.soulshot_count = val.parse().unwrap_or(0),
                                "spiritshot_count" => {
                                    row.spiritshot_count = val.parse().unwrap_or(0);
                                }
                                "org_mp_regen" => row.regen_mp = java_float(&val),
                                "consume_meal_in_normal" => {
                                    row.consume_meal_in_normal = val.parse().unwrap_or(0);
                                }
                                "consume_meal_in_battle" => {
                                    row.consume_meal_in_battle = val.parse().unwrap_or(0);
                                }
                                // `(long) set.getDouble("exp")`: every species'
                                // top rows carry a fraction (`35216482660.8`),
                                // which an integer parse read as 0.
                                "exp" => {
                                    row.exp = val
                                        .parse::<f64>()
                                        .map_or(0, commons::number::ToNumber::to_i64);
                                }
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
                        if t.item_id > 0 {
                            by_item.insert(t.item_id, t.npc_id);
                        }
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
    use super::*;

    fn pets(xml: &str) -> PetData {
        let mut data = PetData::default();
        parse_str(xml, &mut data.by_npc, &mut data.by_item);
        data
    }

    /// Two pets with rows at levels 1 and 5, then 3 alone: what one declares
    /// must not reach the other, nor a level reach the species.
    fn two_pets() -> PetData {
        pets(
            r#"<pets>
                <pet id="100" itemId="200">
                    <set name="food" val="18;1; 17;1" />
                    <set name="hungry_limit" val="55" />
                    <set name="load" val="54510" />
                    <set name="sync_level" val="1" />
                    <set name="max_meal" val="9999" />
                    <stats>
                        <stat level="1">
                            <set name="max_meal" val="248" />
                            <set name="load" val="7" />
                            <set name="exp" val="0" />
                            <set name="get_exp_type" val="73" />
                            <set name="consume_meal_in_battle" val="3" />
                            <set name="consume_meal_in_normal" val="2" />
                            <set name="org_pattack" val="2.5" />
                            <set name="org_mattack" val="1.5" />
                            <set name="org_pdefend" val="11.5" />
                            <set name="org_mdefend" val="8.5" />
                            <set name="org_hp" val="20.5" />
                            <set name="org_mp" val="21.5" />
                            <set name="org_hp_regen" val="2" />
                            <set name="org_mp_regen" val="0.9" />
                            <set name="soulshot_count" val="4" />
                            <set name="spiritshot_count" val="5" />
                            <set name="speed_on_ride" walk="60" run="250" slowSwim="70" fastSwim="140" />
                        </stat>
                        <stat level="5">
                            <set name="max_meal" val="300" />
                            <set name="exp" val="35216482660.8" />
                        </stat>
                    </stats>
                </pet>
                <pet id="101">
                    <stats><stat level="3"><set name="max_meal" val="50" /></stat></stats>
                </pet>
                <pet itemId="202"></pet>
            </pets>"#,
        )
    }

    /// The species' own sets, Java's defaults for the ones it does not
    /// declare, and the collar lookup `SummonPet` uses.
    #[test]
    fn a_species_reads_its_sets_or_javas_defaults() {
        let d = two_pets();
        assert_eq!(d.len(), 2, "a pet without an id is skipped");
        let first = d.get(100).expect("pet 100");
        // Java's `HashSet<Integer>` order: by `id & 15`, then as listed.
        assert_eq!(first.food, [1, 17, 18]);
        assert_eq!((first.hungry_limit, first.load), (55, 54510));
        assert!(first.sync_level);

        let second = d.get(101).expect("pet 101");
        commons::assert_empty!(second.food);
        assert_eq!((second.hungry_limit, second.load), (1, 20_000));
        assert!(!second.sync_level);

        assert_eq!(d.by_item_id(200).map(|t| t.npc_id), Some(100));
        assert!(d.is_pet_collar(200));
        assert!(!d.is_pet_collar(0), "pet 101 has no collar");
        assert!(!d.is_pet_collar(202), "the collar of the skipped pet");
    }

    /// Species-wide `<set>`s and per-level ones live in the same element name,
    /// separated only by being inside `<stats>` — the parser must not mix them.
    #[test]
    fn species_and_level_sets_do_not_bleed_into_each_other() {
        let d = two_pets();
        let first = d.get(100).expect("pet 100");
        let row = first.level_row(1).expect("level 1");
        assert_eq!(row.max_meal, 248, "not the species' stray 9999");
        assert_eq!(first.load, 54510, "not level 1's stray 7");
        assert_eq!(row.owner_exp_taken, 73);
        assert_eq!(
            (row.consume_meal_in_normal, row.consume_meal_in_battle),
            (2, 3)
        );
        assert_eq!((row.p_atk, row.m_atk), (2.5, 1.5));
        assert_eq!((row.p_def, row.m_def), (11.5, 8.5));
        assert_eq!((row.max_hp, row.max_mp), (20.5, 21.5));
        assert_eq!(
            (row.regen_hp, row.regen_mp),
            (2.0, f64::from(0.9f32)),
            "Java floats"
        );
        assert_eq!((row.soulshot_count, row.spiritshot_count), (4, 5));
        assert_eq!((row.ride_walk_spd, row.ride_run_spd), (60.0, 250.0));
        assert_eq!(
            (row.ride_slow_swim_spd, row.ride_fast_swim_spd),
            (70.0, 140.0)
        );

        assert_eq!(
            first.exp_for_level(5),
            35_216_482_660,
            "the fraction is cut"
        );
        assert_eq!(first.levels[&5].p_atk, 0.0, "level 1's");
        let second = d.get(101).expect("pet 101");
        assert_eq!(second.levels.len(), 1);
        assert_eq!(second.max_meal(3), 50);
    }

    /// Levels the table has no row for: past the top the top row answers;
    /// below the floor `level_row` has none, so the caller keeps its base.
    #[test]
    fn a_level_outside_the_table_is_clamped() {
        let d = two_pets();
        let pet = d.get(100).expect("pet 100");
        assert_eq!((pet.min_level(), pet.max_level()), (1, 5));
        assert_eq!(pet.level_row(40).map(|r| r.max_meal), Some(300));
        assert!(pet.level_row(0).is_none());

        assert_eq!(pet.max_meal(40), 300);
        assert_eq!(pet.max_meal(4), 248, "the highest row below it");
        assert_eq!(pet.max_meal(0), 0);

        assert_eq!(pet.synced_level(3), 3);
        assert_eq!(pet.synced_level(99), 5);
        assert_eq!(d.get(101).expect("pet 101").synced_level(1), 3);
    }

    /// `available_level` reproduces both shapes Java's `getAvailableLevel`
    /// handles: `skillLevel="0"` scales with the pet's level, a fixed row opens
    /// at its `minLevel`.
    #[test]
    fn pet_skills_scale_or_wait_for_their_level() {
        let d = pets(
            r#"<pet id="100" itemId="200"><skills>
                <skill skillId="1" skillLevel="0" minLevel="0" />
                <skill skillId="2" skillLevel="3" minLevel="20" />
                <skill skillId="2" skillLevel="4" minLevel="30" />
                <skill skillLevel="4" minLevel="30" />
            </skills></pet>"#,
        );
        let pet = d.get(100).expect("pet 100");
        assert_eq!(pet.skills.len(), 3, "the row without a skill id");

        // lvl/10 below 70, floored at 1, then 7 + (lvl - 70)/5.
        for (pet_level, skill_level) in [(5, 1), (40, 4), (69, 6), (70, 7), (75, 8), (99, 12)] {
            assert_eq!(
                pet.available_level(1, pet_level, 12),
                skill_level,
                "pet level {pet_level}"
            );
        }
        assert_eq!(pet.available_level(1, 99, 3), 3, "the skill's own maximum");

        assert_eq!(pet.available_level(2, 19, 99), 1, "Java's `found` tail");
        assert_eq!(pet.available_level(2, 20, 99), 3);
        assert_eq!(pet.available_level(2, 30, 99), 4);
        assert_eq!(pet.available_level(9, 40, 12), 0, "not this pet's skill");
    }
}
