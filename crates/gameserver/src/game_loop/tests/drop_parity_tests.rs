//! The `java` module is an independent copy of the drop algorithm on purpose:
//! it must not share helpers with `death::rewards`, and both must draw the same
//! rolls in the same order.

use super::*;

use data::npc_data::{DropGroup, DropHolder, NpcTemplate};
use rustc_hash::FxHashMap;
use std::cell::Cell;

/// `roll_f64` is `roll(1_000_000) / 1_000_000`, so one queue drives every draw.
struct Rolls {
    values: Vec<i32>,
    pos: Cell<usize>,
}

impl Rolls {
    fn seeded(seed: u64, len: usize) -> Self {
        let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let mut values = Vec::with_capacity(len);
        for _ in 0..len {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            values.push(((state >> 33) % 1_000_000) as i32);
        }
        Self {
            values,
            pos: Cell::new(0),
        }
    }

    /// A forced roll ignores its bound, so item counts in this grid are
    /// arbitrary.
    fn next(&self, _bound: i32) -> i32 {
        let v = self.values[self.pos.get() % self.values.len()];
        self.pos.set(self.pos.get() + 1);
        v
    }

    fn next_f64(&self) -> f64 {
        let v = self.values[self.pos.get() % self.values.len()];
        self.pos.set(self.pos.get() + 1);
        f64::from(v) / 1_000_000.0
    }
}

#[derive(Clone)]
struct Cfg {
    occurrences_normal: i32,
    occurrences_raid: i32,
    death_chance: f64,
    death_amount: f64,
    by_id_chance: FxHashMap<i32, f64>,
    by_id_amount: FxHashMap<i32, f64>,
    adena_min_diff: i32,
    adena_max_diff: i32,
    adena_min_gap_chance: f64,
    item_min_diff: i32,
    item_max_diff: i32,
    item_min_gap_chance: f64,
}

/// Adena's per-id chance override puts it over 100%, outside the occurrence
/// budget.
fn dist_cfg() -> Cfg {
    Cfg {
        occurrences_normal: 1,
        occurrences_raid: 1,
        death_chance: 1.0,
        death_amount: 1.0,
        by_id_chance: FxHashMap::from_iter([(57, 50.0), (6360, 50.0)]),
        by_id_amount: FxHashMap::from_iter([(57, 30.0), (6360, 15.0)]),
        adena_min_diff: 8,
        adena_max_diff: 15,
        adena_min_gap_chance: 10.0,
        item_min_diff: 5,
        item_max_diff: 10,
        item_min_gap_chance: 10.0,
    }
}

mod java {
    use super::{Cfg, Rolls};
    use commons::number::ToNumber;
    use data::npc_data::{DropHolder, NpcTemplate};
    use rustc_hash::FxHashMap;

    const ADENA: i32 = 57;

    fn map(value: f64, in_min: f64, in_max: f64, out_min: f64, out_max: f64) -> f64 {
        data::model::formulas::progression::map_range(value, in_min, in_max, out_min, out_max)
    }

    /// Herb and raid multipliers are left out: both are 1 and the grid has no
    /// herb.
    fn rate(by_id: &FxHashMap<i32, f64>, item_id: i32, otherwise: f64) -> f64 {
        by_id.get(&item_id).copied().unwrap_or(otherwise)
    }

    /// `death::rewards` rounds and floors at 1 where this truncates; the two
    /// agree only for integer rates.
    fn amount(rolls: &Rolls, drop: &DropHolder, cfg: &Cfg) -> i64 {
        let base = if drop.max > drop.min {
            drop.min + i64::from(rolls.next((drop.max - drop.min + 1).to_i32()))
        } else {
            drop.min
        };
        let rate = rate(&cfg.by_id_amount, drop.item_id, cfg.death_amount);
        (base.to_f64() * rate).round().max(1.0).to_i64()
    }

    pub fn calculate_drops(
        t: &NpcTemplate,
        killer_level: i32,
        cfg: &Cfg,
        rolls: &Rolls,
    ) -> Vec<(i32, i64)> {
        let mut out = Vec::new();
        if !t.drop_groups.is_empty() {
            out.extend(group_drops(t, killer_level, cfg, rolls));
        }
        if !t.drop_list_death.is_empty() {
            out.extend(ungrouped_drops(
                &t.drop_list_death,
                t,
                killer_level,
                cfg,
                rolls,
            ));
        }
        out
    }

    fn level_gap_chance(t: &NpcTemplate, killer_level: i32, cfg: &Cfg, item_id: i32) -> f64 {
        let (min_diff, max_diff, min_chance) = if item_id == ADENA {
            (
                cfg.adena_min_diff,
                cfg.adena_max_diff,
                cfg.adena_min_gap_chance,
            )
        } else {
            (
                cfg.item_min_diff,
                cfg.item_max_diff,
                cfg.item_min_gap_chance,
            )
        };
        map(
            f64::from(t.level - killer_level),
            -f64::from(max_diff),
            -f64::from(min_diff),
            min_chance,
            100.0,
        )
    }

    fn occurrences(t: &NpcTemplate, cfg: &Cfg) -> i32 {
        if t.is_raid() {
            cfg.occurrences_raid
        } else {
            cfg.occurrences_normal
        }
    }

    fn evict(
        random_drops: &mut Vec<(i32, i64)>,
        calculated_drops: &mut Vec<(i32, i64)>,
    ) -> (i32, i64) {
        let cached_item = random_drops.remove(0);
        if let Some(pos) = calculated_drops.iter().position(|&d| d == cached_item) {
            calculated_drops.remove(pos);
        }
        cached_item
    }

    /// Not shared with the ungrouped pass: this one evicts only at x1 rates and
    /// it alone breaks.
    fn group_drops(
        t: &NpcTemplate,
        killer_level: i32,
        cfg: &Cfg,
        rolls: &Rolls,
    ) -> Vec<(i32, i64)> {
        let mut drop_occurrence_counter = occurrences(t, cfg);
        let mut calculated_drops = Vec::new();
        let mut random_drops = Vec::new();
        let mut cached_item = None;
        if drop_occurrence_counter > 0 {
            for group in &t.drop_groups {
                let mut total_chance = 0.0;
                // One x1 chance draw per group, reused down its cumulative
                // lines.
                let mut group_roll: Option<f64> = None;
                for drop_item in &group.items {
                    let rate_chance = rate(&cfg.by_id_chance, drop_item.item_id, cfg.death_chance);
                    #[expect(clippy::float_cmp, reason = "Java asks for exactly 1, no rate")]
                    let unrated = rate_chance == 1.0;
                    if unrated {
                        total_chance += drop_item.chance;
                    } else {
                        total_chance = drop_item.chance;
                    }
                    let group_item_chance = total_chance * (group.chance / 100.0) * rate_chance;

                    if drop_occurrence_counter == 0
                        && group_item_chance < 100.0
                        && !random_drops.is_empty()
                        && !calculated_drops.is_empty()
                    {
                        if unrated && !random_drops.is_empty() {
                            cached_item = Some(evict(&mut random_drops, &mut calculated_drops));
                        }
                        drop_occurrence_counter = 1;
                    }

                    let gap = level_gap_chance(t, killer_level, cfg, drop_item.item_id);
                    if rolls.next_f64() * 100.0 > gap {
                        continue;
                    }
                    let roll = if unrated {
                        *group_roll.get_or_insert_with(|| rolls.next_f64() * 100.0)
                    } else {
                        rolls.next_f64() * 100.0
                    };
                    if roll >= group_item_chance {
                        continue;
                    }
                    let drop = (drop_item.item_id, amount(rolls, drop_item, cfg));

                    // `group_item_chance` already carries the per-id rate.
                    let under_100 = group_item_chance < 100.0;
                    if under_100 {
                        drop_occurrence_counter -= 1;
                        if unrated {
                            random_drops.push(drop);
                        }
                    }
                    calculated_drops.push(drop);
                    if unrated {
                        break;
                    }
                }
            }
        }
        if drop_occurrence_counter > 0
            && let Some(item) = cached_item
        {
            calculated_drops.push(item);
        }
        calculated_drops
    }

    /// Unlike the grouped pass, this one evicts unconditionally and never
    /// breaks.
    fn ungrouped_drops(
        list: &[DropHolder],
        t: &NpcTemplate,
        killer_level: i32,
        cfg: &Cfg,
        rolls: &Rolls,
    ) -> Vec<(i32, i64)> {
        let mut drop_occurrence_counter = occurrences(t, cfg);
        let mut calculated_drops = Vec::new();
        let mut random_drops = Vec::new();
        let mut cached_item = None;
        if drop_occurrence_counter > 0 {
            for drop_item in list {
                if drop_occurrence_counter == 0
                    && drop_item.chance < 100.0
                    && !random_drops.is_empty()
                    && !calculated_drops.is_empty()
                {
                    cached_item = Some(evict(&mut random_drops, &mut calculated_drops));
                    drop_occurrence_counter = 1;
                }

                let gap = level_gap_chance(t, killer_level, cfg, drop_item.item_id);
                if rolls.next_f64() * 100.0 > gap {
                    continue;
                }
                let rate_chance = rate(&cfg.by_id_chance, drop_item.item_id, cfg.death_chance);
                if rolls.next_f64() * 100.0 >= drop_item.chance * rate_chance {
                    continue;
                }
                let drop = (drop_item.item_id, amount(rolls, drop_item, cfg));

                let under_100 = match cfg.by_id_chance.get(&drop_item.item_id) {
                    Some(&item_chance) => drop_item.chance * item_chance < 100.0,
                    None => drop_item.chance < 100.0,
                };
                if under_100 {
                    drop_occurrence_counter -= 1;
                    random_drops.push(drop);
                }
                calculated_drops.push(drop);
            }
        }
        if drop_occurrence_counter > 0
            && let Some(item) = cached_item
        {
            calculated_drops.push(item);
        }
        calculated_drops
    }
}

fn dropper(
    npc_id: i32,
    level: i32,
    ungrouped: Vec<DropHolder>,
    groups: Vec<(f64, Vec<DropHolder>)>,
) -> NpcTemplate {
    let mut t = data::npc_data::default_template(npc_id);
    t.level = level;
    t.drop_list_death = ungrouped;
    t.drop_groups = groups
        .into_iter()
        .map(|(chance, items)| DropGroup { chance, items })
        .collect();
    t
}

fn templates() -> Vec<(&'static str, NpcTemplate)> {
    let plain = drop_lines([
        (116, 1, 1, 7.027),
        (118, 1, 1, 5.579),
        (112, 1, 1, 2.092),
        (57, 13, 30, 70.0),
        (17, 10, 30, 15.52),
        (1868, 1, 1, 6.222),
        (1867, 1, 1, 4.202),
    ]);
    // A 100% line is outside the budget and must always drop.
    let guaranteed = drop_lines([(1060, 1, 1, 100.0), (116, 1, 1, 40.0), (118, 1, 1, 40.0)]);
    let grouped = vec![
        (
            70.0,
            drop_lines([(1342, 1, 1, 12.5), (1343, 1, 1, 25.0), (1344, 1, 2, 62.5)]),
        ),
        (30.0, drop_lines([(2000, 1, 1, 50.0), (2001, 1, 1, 50.0)])),
    ];
    let mixed_group = vec![(80.0, drop_lines([(1342, 1, 1, 30.0), (1343, 1, 1, 70.0)]))];
    let mixed_list = drop_lines([(57, 100, 200, 80.0), (116, 1, 1, 30.0), (118, 1, 1, 30.0)]);
    // A per-id-rated line leaves the cumulative branch mid-group and stops the
    // group breaking.
    let rated_group = vec![(
        100.0,
        drop_lines([(1342, 1, 1, 20.0), (6360, 1, 1, 1.5), (1343, 1, 1, 20.0)]),
    )];

    vec![
        ("plain monster", dropper(90001, 20, plain, vec![])),
        ("guaranteed line", dropper(90002, 20, guaranteed, vec![])),
        ("grouped", dropper(90003, 40, vec![], grouped)),
        (
            "grouped + ungrouped",
            dropper(90004, 40, mixed_list, mixed_group),
        ),
        (
            "group with a rated line",
            dropper(90005, 40, vec![], rated_group),
        ),
    ]
}

fn drop_test_world() -> (World, i32) {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let cfg = dist_cfg();
    {
        let r = &mut world.cfg.rates;
        r.drop_max_occurrences_normal = cfg.occurrences_normal;
        r.drop_max_occurrences_raidboss = cfg.occurrences_raid;
        r.death_drop_chance_multiplier = cfg.death_chance;
        r.death_drop_amount_multiplier = cfg.death_amount;
        r.drop_chance_by_id = cfg.by_id_chance.clone();
        r.drop_amount_by_id = cfg.by_id_amount.clone();
        r.drop_adena_min_level_difference = cfg.adena_min_diff;
        r.drop_adena_max_level_difference = cfg.adena_max_diff;
        r.drop_adena_min_level_gap_chance = cfg.adena_min_gap_chance;
        r.drop_item_min_level_difference = cfg.item_min_diff;
        r.drop_item_max_level_difference = cfg.item_max_diff;
        r.drop_item_min_level_gap_chance = cfg.item_min_gap_chance;
    }
    world.cfg.premium.enabled = false;
    let killer = 3001;
    let chr = dummy_char(killer, "Killer");
    crate::game_loop::client::lobby::enter_world::spawn_into(
        Player::from_char(&world.data, &chr),
        &mut world,
    );
    (world, killer)
}

#[test]
fn drop_lists_match_java_across_the_grid() {
    let cfg = dist_cfg();
    let (mut world, killer) = drop_test_world();
    let mut cases = 0usize;
    let mut non_empty = 0usize;
    for (name, t) in templates() {
        for killer_level in [1, 18, 20, 22, 30, 45, 60] {
            for seed in 0..40u64 {
                world.player_mut(killer).level = killer_level;

                let script = Rolls::seeded(seed, 64);
                world.forced_rolls.borrow_mut().clear();
                world
                    .forced_rolls
                    .borrow_mut()
                    .extend(script.values.iter().copied().cycle().take(512));
                let ours = crate::game_loop::death::roll_drops(&mut world, &t, killer, false);

                let script = Rolls::seeded(seed, 64);
                let theirs = java::calculate_drops(&t, killer_level, &cfg, &script);

                assert_eq!(
                    ours, theirs,
                    "{name} diverged — killer level {killer_level}, seed {seed}"
                );
                cases += 1;
                non_empty += usize::from(!ours.is_empty());
            }
        }
    }
    assert!(cases > 1_000, "the grid collapsed to {cases} cases");
    assert!(
        non_empty * 4 > cases,
        "only {non_empty}/{cases} rolls dropped anything — the grid is not exercising the algorithm"
    );
}

/// Adena never spends the occurrence budget: its ×50 override puts the computed
/// chance past 100%.
#[test]
fn adena_does_not_spend_the_occurrence_budget() {
    let (mut world, killer) = drop_test_world();
    world.player_mut(killer).level = 20;
    let mut t = data::npc_data::default_template(90010);
    t.level = 20;
    t.drop_list_death = drop_lines([(116, 1, 1, 100.0), (57, 13, 30, 70.0), (118, 1, 1, 100.0)]);
    world.forced_rolls.borrow_mut().clear();
    world.forced_rolls.borrow_mut().extend([0; 64]);
    let drops = crate::game_loop::death::roll_drops(&mut world, &t, killer, false);
    let ids: Vec<i32> = drops.iter().map(|&(id, _)| id).collect();
    assert_eq!(
        ids,
        vec![116, 57, 118],
        "the 100 % lines and the adena line all drop"
    );
    assert_eq!(
        drops[1].1,
        13 * 30,
        "adena's per-id amount override (×30) applies to the rolled count"
    );
}
