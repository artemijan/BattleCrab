//! Trait tables: an absent entry reads 1.0 attacking and 0.0 defending, and
//! whether the trait is in the set at all is a separate question some gates
//! ask.

use super::*;

use crate::game_loop::skills::effects as port;
use data::model::components::stats::{AttackTraits, DefenceTraits};
use data::model::skill::traits::{TraitType, WeaknessTrait};
use data::model::stats::Stat;

mod java {
    use data::model::skill::traits::TraitType;

    /// `None` in `attack` or `defence`: the trait is not in that side's set.
    pub fn general_trait_bonus(
        trait_type: TraitType,
        attack: Option<f64>,
        defence: Option<f64>,
        invulnerable: bool,
        ignore_resistance: bool,
    ) -> f64 {
        if trait_type == TraitType::None {
            return 1.0;
        }
        if invulnerable {
            return 0.0;
        }
        match trait_type.group() {
            2 => {
                if attack.is_none() || defence.is_none() {
                    return 1.0;
                }
            }
            3 => {
                if ignore_resistance {
                    return 1.0;
                }
            }
            _ => return 1.0,
        }
        (attack.unwrap_or(1.0) - defence.unwrap_or(0.0)).max(0.05)
    }

    /// The invulnerability test reads the skill's own trait, not the loop's, so
    /// immunity to it suppresses the whole product.
    pub fn weakness_bonus(
        skill_trait: TraitType,
        invulnerable_to_skill_trait: bool,
        attack: &dyn Fn(TraitType) -> Option<f64>,
        defence: &dyn Fn(TraitType) -> Option<f64>,
    ) -> f64 {
        let mut result = 1.0;
        for trait_type in TraitType::ALL_WEAKNESS {
            if trait_type != skill_trait
                && defence(trait_type).is_some()
                && attack(trait_type).is_some()
                && !invulnerable_to_skill_trait
            {
                result *= (attack(trait_type).unwrap_or(1.0) - defence(trait_type).unwrap_or(0.0))
                    .max(0.05);
            }
        }
        result
    }

    /// `Formulas.calcWeaponTraitBonus`:
    ///
    /// ```java
    /// return Math.max(0.22, 1.0 - target.getStat().getDefenceTrait(attacker.getAttackType().getTraitType()));
    /// ```
    ///
    /// No membership gate on this one — the raw table value is read, so an
    /// absent entry is a clean 1.0.
    pub fn weapon_trait_bonus(defence: Option<f64>) -> f64 {
        (1.0 - defence.unwrap_or(0.0)).max(0.22)
    }

    /// `Formulas.calcAttackTraitBonus`:
    ///
    /// ```java
    /// final double weaponTraitBonus = calcWeaponTraitBonus(attacker, target);
    /// if (weaponTraitBonus == 0) return 0;
    /// double weaknessBonus = 1.0;
    /// for (TraitType traitType : TraitType.values())
    /// {
    ///     if (traitType.getType() == 2)
    ///     {
    ///         weaknessBonus *= calcGeneralTraitBonus(attacker, target, traitType, true);
    ///         if (weaknessBonus == 0) return 0;
    ///     }
    /// }
    /// return Math.max(weaponTraitBonus * weaknessBonus, 0.05);
    /// ```
    pub fn attack_trait_bonus(
        weapon_defence: Option<f64>,
        invulnerable: &dyn Fn(TraitType) -> bool,
        attack: &dyn Fn(TraitType) -> Option<f64>,
        defence: &dyn Fn(TraitType) -> Option<f64>,
    ) -> f64 {
        let weapon = weapon_trait_bonus(weapon_defence);
        if weapon == 0.0 {
            return 0.0;
        }
        let mut weakness = 1.0;
        for trait_type in TraitType::ALL_WEAKNESS {
            weakness *= general_trait_bonus(
                trait_type,
                attack(trait_type),
                defence(trait_type),
                invulnerable(trait_type),
                true,
            );
            if weakness == 0.0 {
                return 0.0;
            }
        }
        (weapon * weakness).max(0.05)
    }
}

fn traits_under_test() -> [TraitType; 4] {
    [
        TraitType::Shock,
        TraitType::Weakness(WeaknessTrait::Dragon),
        TraitType::Weapon(data::model::skill::traits::WeaponTrait::Bow),
        TraitType::None,
    ]
}

const ATTACK_VALUES: &[Option<f64>] = &[None, Some(1.0), Some(1.15), Some(1.71), Some(0.8)];
const DEFENCE_VALUES: &[Option<f64>] = &[None, Some(0.0), Some(0.3), Some(1.0), Some(-0.15)];

fn world_with_two_actors() -> (World, i32, i32) {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let attacker = 3001;
    let target = 3002;
    for (oid, name) in [(attacker, "Attacker"), (target, "Target")] {
        let chr = dummy_char(oid, name);
        crate::game_loop::client::lobby::enter_world::spawn_into(
            Player::from_char(&world.data, &chr),
            &mut world,
        );
    }
    (world, attacker, target)
}

fn set_tables(
    world: &mut World,
    attacker: i32,
    target: i32,
    attack: &[(TraitType, Option<f64>)],
    resist: &[(TraitType, Option<f64>)],
    invulnerable: Option<TraitType>,
) {
    world.objects.remove_component::<AttackTraits>(&attacker);
    world.objects.remove_component::<DefenceTraits>(&target);
    let mut at = AttackTraits::default();
    at.values
        .extend(attack.iter().filter_map(|&(t, v)| Some((t, v?))));
    if !at.values.is_empty() {
        world.objects.add_components(&attacker, at);
    }
    let mut dt = DefenceTraits::default();
    dt.resist
        .extend(resist.iter().filter_map(|&(t, v)| Some((t, v?))));
    dt.invulnerable.extend(invulnerable);
    if !dt.resist.is_empty() || !dt.invulnerable.is_empty() {
        world.objects.add_components(&target, dt);
    }
}

#[test]
fn general_trait_bonus_matches_java_across_the_grid() {
    let (mut world, attacker, target) = world_with_two_actors();
    let mut cases = 0usize;
    for trait_type in traits_under_test() {
        for &attack in ATTACK_VALUES {
            for &defence in DEFENCE_VALUES {
                for invulnerable in [false, true] {
                    for ignore_resistance in [false, true] {
                        set_tables(
                            &mut world,
                            attacker,
                            target,
                            &[(trait_type, attack)],
                            &[(trait_type, defence)],
                            invulnerable.then_some(trait_type),
                        );
                        let ours = port::calc_general_trait_bonus(
                            &world,
                            attacker,
                            target,
                            trait_type,
                            ignore_resistance,
                        );
                        let theirs = java::general_trait_bonus(
                            trait_type,
                            attack,
                            defence,
                            invulnerable,
                            ignore_resistance,
                        );
                        assert!(
                            (ours - theirs).abs() < 1e-9,
                            "general trait bonus diverged — {trait_type:?}, attack {attack:?}, \
                             defence {defence:?}, invulnerable {invulnerable}, ignore \
                             {ignore_resistance}: {ours} vs {theirs}"
                        );
                        cases += 1;
                    }
                }
            }
        }
    }
    assert!(cases > 300, "the grid collapsed to {cases} cases");
}

#[test]
fn weakness_bonus_matches_java_across_the_grid() {
    let (mut world, attacker, target) = world_with_two_actors();
    let dragon = TraitType::Weakness(WeaknessTrait::Dragon);
    let giant = TraitType::Weakness(WeaknessTrait::Giant);
    let mut cases = 0usize;
    for &attack in ATTACK_VALUES {
        for &defence in DEFENCE_VALUES {
            for invulnerable in [false, true] {
                for skill_trait in [dragon, giant, TraitType::Shock] {
                    set_tables(
                        &mut world,
                        attacker,
                        target,
                        &[(dragon, attack)],
                        &[(dragon, defence)],
                        invulnerable.then_some(skill_trait),
                    );
                    let ours = port::calc_weakness_bonus(&world, attacker, target, skill_trait);
                    let theirs = java::weakness_bonus(
                        skill_trait,
                        invulnerable,
                        &|t| if t == dragon { attack } else { None },
                        &|t| if t == dragon { defence } else { None },
                    );
                    assert!(
                        (ours - theirs).abs() < 1e-9,
                        "weakness bonus diverged — skill trait {skill_trait:?}, attack \
                         {attack:?}, defence {defence:?}, invulnerable {invulnerable}: {ours} \
                         vs {theirs}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 100, "the grid collapsed to {cases} cases");
}

#[test]
fn weapon_and_attack_trait_bonuses_match_java_across_the_grid() {
    let (mut world, attacker, target) = world_with_two_actors();
    let dragon = TraitType::Weakness(WeaknessTrait::Dragon);
    // Bare-handed, the trait looked up is `TraitType::None`, not fist.
    let fist = TraitType::None;
    let mut cases = 0usize;
    for &defence in DEFENCE_VALUES {
        for &weakness_attack in ATTACK_VALUES {
            for &weakness_defence in DEFENCE_VALUES {
                for invulnerable in [false, true] {
                    set_tables(
                        &mut world,
                        attacker,
                        target,
                        &[(dragon, weakness_attack)],
                        &[(fist, defence), (dragon, weakness_defence)],
                        invulnerable.then_some(dragon),
                    );

                    let ours = port::calc_weapon_trait_bonus(&world, attacker, target);
                    let theirs = java::weapon_trait_bonus(defence);
                    assert!(
                        (ours - theirs).abs() < 1e-9,
                        "weapon trait bonus diverged — defence {defence:?}: {ours} vs {theirs}"
                    );

                    let ours = port::calc_attack_trait_bonus(&world, attacker, target);
                    let theirs = java::attack_trait_bonus(
                        defence,
                        &|t| invulnerable && t == dragon,
                        &|t| if t == dragon { weakness_attack } else { None },
                        &|t| {
                            if t == dragon { weakness_defence } else { None }
                        },
                    );
                    assert!(
                        (ours - theirs).abs() < 1e-9,
                        "attack trait bonus diverged — weapon defence {defence:?}, weakness \
                         {weakness_attack:?}/{weakness_defence:?}, invulnerable \
                         {invulnerable}: {ours} vs {theirs}"
                    );
                    cases += 2;
                }
            }
        }
    }
    assert!(cases > 100, "the grid collapsed to {cases} cases");
}

/// The made-up sword swings at 600 against the class's 300, so the armed cast
/// takes half as long.
#[test]
fn a_physical_skill_casts_at_the_weapons_attack_speed() {
    const CASTER: i32 = 3001;
    const SWORD: i32 = 7_702;
    const SKILL: i32 = 9_700;

    fn cast_time(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
        drain(rx);
        handle_request_magic_skill_use(world, 1, &magic_skill_use_body(SKILL, false));
        let packets = drain(rx);
        let start = packets
            .iter()
            .find(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
            .expect("the cast starts");
        // Casting bar, caster, target, skill id, level, then the hit time.
        let hit_time = i32::from_le_bytes(start[21..25].try_into().unwrap());
        advance_ticks(world, 60);
        hit_time
    }

    let (mut world, _db, _l) = combat_test_world();
    shot_weapon(
        &mut world,
        SWORD,
        data::item_data::kinds::CrystalType::None,
        0,
        0,
    );
    world
        .data
        .item_data
        .insert_stats_for_test(SWORD, vec![(Stat::PhysicalAttackSpeed, 600.0)]);
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    learn_skill(
        &mut world,
        CASTER,
        &Skill {
            id: SKILL,
            magic_type: 0,
            target_type: TargetType::Self_,
            hit_time: 4000,
            ..cast_test_base_skill()
        },
    );

    let bare = cast_time(&mut world, &mut rx);
    grant_and_equip(&mut world, CASTER, 1, SWORD);
    let armed = cast_time(&mut world, &mut rx);

    assert!(armed > 1000, "not on the launch-time floor: {armed}");
    // Two milliseconds for the truncation of either time.
    assert!(
        (bare - 2 * armed).abs() <= 2,
        "twice the attack speed, half the cast: {bare} bare-handed, {armed} armed"
    );
}

/// The counter's bonuses take the one being countered as `attacker`, so the
/// weapon term reads the counter-attacker's resistance table.
#[test]
fn the_counter_attack_reads_the_defenders_table_java_side_up() {
    const MELEE_SKILL: i32 = 3;
    let (mut world, attacker, counterer) = world_with_two_actors();
    world.data.skill_data = dist::skills_owned();

    for oid in [attacker, counterer] {
        let cs = world.comp_mut::<CombatStats>(oid);
        cs.p_atk = 100.0;
        cs.p_def = 100.0;
    }
    // `dummy_char` spawns with no HP and a dead actor takes no counter.
    {
        let v = world.vitals_mut(attacker);
        v.max_hp = 10_000;
        v.cur_hp = 10_000.0;
        v.dead = false;
    }
    set_add_modifier(
        &mut world,
        counterer,
        Stat::VengeanceSkillPhysicalDamage,
        100.0,
    );

    let counter_damage = |world: &mut World, resist_on: Option<i32>| -> f64 {
        for oid in [attacker, counterer] {
            world.objects.remove_component::<DefenceTraits>(&oid);
        }
        if let Some(oid) = resist_on {
            let mut dt = DefenceTraits::default();
            dt.resist.insert(TraitType::None, 0.5);
            world.objects.add_components(&oid, dt);
        }
        world
            .objects
            .get_component_mut::<data::model::components::stats::PlayerVitals>(&attacker)
            .expect("cp")
            .cur_cp = 0.0;
        let before = world.vitals(attacker).cur_hp;
        world.force_roll(0);
        crate::game_loop::skills::effects::damage::calc_counter_attack(
            world,
            attacker,
            counterer,
            MELEE_SKILL,
            false,
        );
        let after = world.vitals(attacker).cur_hp;
        let max_hp = f64::from(world.vitals(attacker).max_hp);
        world.vitals_mut(attacker).cur_hp = max_hp;
        before - after
    };

    let plain = counter_damage(&mut world, None);
    assert!(plain > 0.0, "the counter lands at all ({plain})");
    let resisted_on_counterer = counter_damage(&mut world, Some(counterer));
    let resisted_on_attacker = counter_damage(&mut world, Some(attacker));

    assert!(
        (resisted_on_counterer - plain * 0.5).abs() < 1e-6,
        "Java reads the table of the actor it calls `target` — the counter-attacker \
         ({resisted_on_counterer} vs {plain})"
    );
    assert!(
        (resisted_on_attacker - plain).abs() < 1e-6,
        "and not the one taking the damage ({resisted_on_attacker} vs {plain})"
    );
}
