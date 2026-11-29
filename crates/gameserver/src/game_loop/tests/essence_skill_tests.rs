//! Essence skill-layer deltas (E7): the class-point conditions and
//! `Modify*Points` effects, the new conditions, and the `PET` /
//! `TARGET_OR_SELF` target types.

use super::*;

use crate::game_loop::character::class_points;
use crate::game_loop::skills::cast::resolve_cast_target;
use crate::game_loop::skills::conditions::check_for_test;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::model::Player;
use crate::model::components::space::Position;
use crate::model::skill::condition::{PointPool, SkillCondition};
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::TargetType;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 2201;
const OTHER: i32 = 2202;
const CID: u32 = 1;

const DEATH_POINTS_PASSIVE: i32 = 45352;
const DEVOUR: i32 = 45389;
const MOON_INFLUENCE: i32 = 88409;
const INSTIGATOR: i32 = 45280;
const DARK_ASSASSIN_TRANSFORMATION: i32 = 1801;
const PIRATE_TRANSFORMATION: i32 = 1800;
const REMOVE: i32 = 47247;

fn skill(id: i32, level: i32) -> Skill {
    dist::skills()
        .get(id, level)
        .cloned()
        .unwrap_or_else(|| panic!("dist skill {id}/{level}"))
}

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    drain(&mut rx);
    (world, rx)
}

fn pos(world: &World, oid: i32) -> Position {
    *world.objects.get_component::<Position>(&oid).unwrap()
}

/// Devour (45389): `DeathPoints amount=500 less=true` and
/// `ModifyDeathPoints 500`, capped by the Death Points passive.
#[test]
fn devour_reads_and_fills_death_points() {
    let (mut world, _rx) = world();
    let devour = skill(DEVOUR, 1);
    assert_eq!(
        devour.conditions,
        vec![SkillCondition::ClassPoints {
            pool: PointPool::Death,
            amount: 500,
            less: true,
        }]
    );
    assert!(devour.effects.iter().any(|e| matches!(
        e,
        SkillEffect::ModifyClassPoints {
            pool: PointPool::Death,
            amount: 500,
            max: false,
        }
    )));

    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(DEATH_POINTS_PASSIVE, 3);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &devour);
    assert_eq!(class_points::points(&world, PLAYER).death, 500);
    assert!(check_for_test(&world, PLAYER, PLAYER, &devour.conditions));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &devour);
    assert_eq!(class_points::points(&world, PLAYER).death, 1000);
    assert!(!check_for_test(&world, PLAYER, PLAYER, &devour.conditions));
}

/// A non-player caster has no pools, so a point condition refuses it.
#[test]
fn point_conditions_refuse_a_non_player() {
    let (world, _rx) = world();
    let cond = [SkillCondition::ClassPoints {
        pool: PointPool::Wolf,
        amount: 0,
        less: true,
    }];
    assert!(check_for_test(&world, PLAYER, PLAYER, &cond));
    assert!(!check_for_test(&world, 999_999, PLAYER, &cond));
}

/// `ModifyAssassinationPoints` reads `amount × 10000`; Kill Points (87342)
/// also carries a `chance` param that Java's handler never reads.
#[test]
fn assassination_amounts_are_scaled() {
    assert!(matches!(
        skill(87342, 1).effects.as_slice(),
        [SkillEffect::ModifyClassPoints {
            pool: PointPool::Assassination,
            amount: 10000,
            max: false,
        }]
    ));
}

/// Moon Influence (88409) adds wolf points; a `…Max` raise lifts the cap
/// without touching the current value.
#[test]
fn wolf_points_and_their_cap() {
    let (mut world, _rx) = world();
    let moon = skill(MOON_INFLUENCE, 1);
    let amount = moon
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::ModifyClassPoints {
                pool: PointPool::Wolf,
                amount,
                max: false,
            } => Some(*amount),
            _ => None,
        })
        .expect("ModifyWolfPoints");
    apply_skill_effects(&mut world, PLAYER, PLAYER, &moon);
    assert_eq!(class_points::points(&world, PLAYER).wolf, amount.min(1000));

    class_points::set_wolf_points(&mut world, PLAYER, 1000);
    class_points::modify(&mut world, PLAYER, PointPool::Wolf, 500, true);
    let p = class_points::points(&world, PLAYER);
    assert_eq!((p.wolf, p.max_wolf), (1000, 1500));
    class_points::modify(&mut world, PLAYER, PointPool::Wolf, 800, false);
    assert_eq!(class_points::points(&world, PLAYER).wolf, 1500);
}

/// Instigator (45280) pumps `BEAST_POINTS_ADD` by its `amount`, and the
/// beast-point cap includes it.
#[test]
fn instigator_raises_the_beast_point_cap() {
    let (mut world, _rx) = world();
    let instigator = skill(INSTIGATOR, 1);
    let add = instigator
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::StatModifier(m) if m.stat == crate::model::stats::Stat::BeastPointsAdd => {
                Some(m.amount)
            }
            _ => None,
        })
        .expect("ModifyBeastPointsMax");
    assert_eq!(add, 850.0);

    class_points::calculate_max_beast_points(&mut world, PLAYER);
    let before = class_points::points(&world, PLAYER).max_beast;
    learn_skill(&mut world, PLAYER, &instigator);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    class_points::calculate_max_beast_points(&mut world, PLAYER);
    assert_eq!(class_points::points(&world, PLAYER).max_beast, before + 850);
}

/// Dark Assassin Transformation (1801) is refused while the Pirate
/// transformation (1800) is on.
#[test]
fn not_affected_by_skill_refuses_while_the_buff_is_on() {
    let (mut world, _rx) = world();
    let dark = skill(DARK_ASSASSIN_TRANSFORMATION, 1);
    assert!(
        dark.conditions
            .contains(&SkillCondition::NotAffectedBySkill {
                skill_id: PIRATE_TRANSFORMATION,
                skill_level: -1,
            })
    );
    let cond = [SkillCondition::NotAffectedBySkill {
        skill_id: PIRATE_TRANSFORMATION,
        skill_level: -1,
    }];
    assert!(check_for_test(&world, PLAYER, PLAYER, &cond));
    give_flag_buff(&mut world, PLAYER, PIRATE_TRANSFORMATION, 0);
    assert!(!check_for_test(&world, PLAYER, PLAYER, &cond));

    // With a level, a lower level of the buff still passes.
    let leveled = [SkillCondition::NotAffectedBySkill {
        skill_id: PIRATE_TRANSFORMATION,
        skill_level: 2,
    }];
    assert!(check_for_test(&world, PLAYER, PLAYER, &leveled));
}

#[test]
fn has_vitality_points_needs_the_amount() {
    let (mut world, _rx) = world();
    let cond = [SkillCondition::HasVitalityPoints { amount: 1 }];
    crate::game_loop::character::vitality::set_vitality_points(&mut world, PLAYER, 0, true);
    assert!(!check_for_test(&world, PLAYER, PLAYER, &cond));
    crate::game_loop::character::vitality::set_vitality_points(&mut world, PLAYER, 100, true);
    assert!(check_for_test(&world, PLAYER, PLAYER, &cond));
}

/// `PET`: the caster's pet, or a refusal when there is none.
#[test]
fn pet_target_type_aims_at_the_pet() {
    let (mut world, _rx) = world();
    let mut potion = skill(49502, 1);
    assert_eq!(potion.target_type, TargetType::Pet);
    potion.cast_range = -1;
    let player = world
        .objects
        .get_component::<Player>(&PLAYER)
        .unwrap()
        .clone();
    let at = pos(&world, PLAYER);
    assert_eq!(
        resolve_cast_target(&world, &player, &at, None, &potion, false, false),
        Err(sm_ids::INVALID_TARGET)
    );

    let (npc, extra) = model::npc::Npc::for_test(7001, 40001, 10, 0, 0, 5000, 30);
    world.objects.spawn(7001, (npc, extra));
    world.objects.add_components(
        &PLAYER,
        crate::model::components::summons::SummonRef {
            pet: Some(7001),
            servitor: None,
        },
    );
    assert_eq!(
        resolve_cast_target(&world, &player, &at, None, &potion, false, false),
        Ok(7001)
    );
}

/// `TARGET_OR_SELF` (Remove 47247): a friendly selection is taken, and a
/// hostile one or none falls back to the caster unless forced.
#[test]
fn target_or_self_falls_back_to_the_caster() {
    let (mut world, mut rx) = world();
    let _other = ingame_caster(&mut world, 2, OTHER, 100, 0);
    let remove = skill(REMOVE, 1);
    assert_eq!(remove.target_type, TargetType::TargetOrSelf);
    let player = world
        .objects
        .get_component::<Player>(&PLAYER)
        .unwrap()
        .clone();
    let at = pos(&world, PLAYER);
    let resolve = |world: &World, target: Option<i32>, ctrl: bool| {
        resolve_cast_target(world, &player, &at, target, &remove, ctrl, false)
    };

    assert_eq!(resolve(&world, None, false), Ok(PLAYER));
    assert_eq!(resolve(&world, Some(OTHER), false), Ok(OTHER));

    spawn_targeted_monster(&mut world, &mut rx, 7002, 50);
    assert_eq!(resolve(&world, Some(7002), false), Ok(PLAYER));
    assert_eq!(resolve(&world, Some(7002), true), Ok(7002));
}

/// Wind Mastery (88650) carries the three `PveRaid*DamageBonus` pumps (+3%),
/// and a player's damage on a monster moves only for its plain PvE pump: Java reads
/// the raid pair only off a raid **attacker**.
#[test]
fn pve_raid_damage_bonuses_do_not_count_for_a_player() {
    use crate::model::stats::{Stat, StatModifierType};
    let (mut world, mut rx) = world();
    let mastery = skill(88650, 1);
    for stat in [
        Stat::PveRaidPhysicalAttackDamage,
        Stat::PveRaidPhysicalSkillDamage,
        Stat::PveRaidMagicalSkillDamage,
    ] {
        assert!(mastery.effects.iter().any(|e| matches!(
            e,
            SkillEffect::StatModifier(m)
                if m.stat == stat && m.mode == StatModifierType::Per && m.amount == 3.0
        )));
    }
    spawn_targeted_monster(&mut world, &mut rx, 7003, 50);
    learn_skill(&mut world, PLAYER, &mastery);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(
        crate::game_loop::helpers::stat_mul(&world, PLAYER, Stat::PveRaidPhysicalAttackDamage),
        1.03
    );
    // `1 + pveAttack·raidAttack − 1`: only the plain PvE pump it also
    // carries shows, with no raid factor on top.
    let plain = crate::game_loop::helpers::stat_mul(&world, PLAYER, Stat::PvePhysicalAttackDamage);
    let bonus = crate::game_loop::skills::effects::pvp_pve_bonus(&world, PLAYER, 7003, None);
    assert!((bonus - plain).abs() < 1e-9, "{bonus} vs {plain}");
}

/// Soulshot/ Spiritshot Damage Up (80200): `ShotsBonus 1 PER` scales
/// `SHOTS_BONUS` after the weapon-enchant base, ×1.01 bare-handed.
#[test]
fn shots_bonus_pumps_the_shot_multiplier() {
    let (mut world, _rx) = world();
    assert_eq!(
        crate::game_loop::combat::shots_bonus_of(&world, PLAYER),
        1.0
    );
    learn_skill(&mut world, PLAYER, &skill(80200, 1));
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    crate::game_loop::helpers::recalculate_player_stats(&mut world, PLAYER);
    let bonus = crate::game_loop::combat::shots_bonus_of(&world, PLAYER);
    assert!((bonus - 1.01).abs() < 1e-12, "{bonus}");
}

/// The single-stat combat pumps parse onto their Essence stats with the
/// datapack's amount and mode.
#[test]
fn combat_stat_effects_parse_onto_their_stats() {
    use crate::model::stats::{Stat, StatModifierType};
    for (id, level, stat, amount, mode) in [
        (88475, 1, Stat::SpeedLimit, 20.0, StatModifierType::Diff),
        (
            88247,
            1,
            Stat::AddMaxMagicCriticalRate,
            50.0,
            StatModifierType::Diff,
        ),
        (531, 1, Stat::BlowRateDefence, -10.0, StatModifierType::Per),
        (
            47681,
            1,
            Stat::MagicAttackRange,
            300.0,
            StatModifierType::Diff,
        ),
        (
            916,
            1,
            Stat::VengeanceSkillMagicDamage,
            20.0,
            StatModifierType::Diff,
        ),
        (
            50353,
            1,
            Stat::ReflectDamagePercentDefense,
            5.0,
            StatModifierType::Diff,
        ),
    ] {
        assert!(
            skill(id, level).effects.iter().any(|e| matches!(
                e,
                SkillEffect::StatModifier(m)
                    if m.stat == stat && m.amount == amount && m.mode == mode
            )),
            "{id}/{level} carries {stat:?} {amount} {mode:?}"
        );
    }
}

/// `SPEED_LIMIT` raises `MaxRunSpeed`, and `ADD_MAX_MAGIC_CRITICAL_RATE`
/// raises `MaxMCritRate`.
#[test]
fn speed_limit_and_max_magic_crit_raise_their_caps() {
    use crate::model::components::stats::{CombatStats, Speeds};
    use crate::model::stats::Stat;
    let (mut world, _rx) = world();
    set_add_modifier(&mut world, PLAYER, Stat::RunSpeed, 1000.0);
    set_add_modifier(&mut world, PLAYER, Stat::MagicCriticalRate, 10_000.0);
    crate::game_loop::helpers::recalculate_player_stats(&mut world, PLAYER);
    let run = |w: &World| w.objects.get_component::<Speeds>(&PLAYER).unwrap().run_spd;
    let mcrit = |w: &World| {
        w.objects
            .get_component::<CombatStats>(&PLAYER)
            .unwrap()
            .m_crit_hit
    };
    let (run_cap, mcrit_cap) = (
        world.data.combat_caps.max_run_speed,
        world.data.combat_caps.max_m_crit_rate,
    );
    assert_eq!(run(&world), run_cap);
    assert_eq!(mcrit(&world), mcrit_cap);

    set_add_modifier(&mut world, PLAYER, Stat::SpeedLimit, 20.0);
    set_add_modifier(&mut world, PLAYER, Stat::AddMaxMagicCriticalRate, 50.0);
    crate::game_loop::helpers::recalculate_player_stats(&mut world, PLAYER);
    assert_eq!(run(&world), run_cap + 20.0);
    assert_eq!(mcrit(&world), mcrit_cap + 50.0);
}

/// `getMagicalAttackRange`: `MAGIC_ATTACK_RANGE` joins a positive cast range
/// only.
#[test]
fn skill_bonus_range_extends_a_positive_cast_range() {
    use crate::game_loop::skills::cast::magical_attack_range;
    let (mut world, _rx) = world();
    let wind_strike = skill(1177, 1);
    let self_buff = skill(88475, 1);
    assert_eq!(wind_strike.cast_range, 600);
    assert!(self_buff.cast_range <= 0);
    set_add_modifier(
        &mut world,
        PLAYER,
        crate::model::stats::Stat::MagicAttackRange,
        300.0,
    );
    assert_eq!(magical_attack_range(&world, PLAYER, &wind_strike), 900);
    assert_eq!(
        magical_attack_range(&world, PLAYER, &self_buff),
        self_buff.cast_range
    );
}

const MOB: i32 = 0x4000_0300;

fn set_pools(world: &mut World, oid: i32, hp: f64, mp: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    v.max_hp = 5000;
    v.cur_hp = hp;
    v.max_mp = 5000;
    v.cur_mp = mp;
}

fn pools(world: &World, oid: i32) -> (f64, f64) {
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    (v.cur_hp, v.cur_mp)
}

/// Arcane Shield 1556/5 (`MpShield 60`): MP pays `amount − 60 %` of the
/// hit, Java's own arithmetic, and HP takes nothing.
#[test]
fn arcane_shield_pays_the_hit_from_mp() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(1556, 5));
    assert_eq!(
        crate::game_loop::helpers::stat_value(
            &world,
            PLAYER,
            crate::model::stats::Stat::ManaShieldPercent,
            0.0
        ),
        60.0
    );
    set_pools(&mut world, PLAYER, 5000.0, 1000.0);
    drain(&mut rx);
    crate::game_loop::combat::player_receive_damage(&mut world, PLAYER, MOB, 100.0);
    assert_eq!(pools(&world, PLAYER), (5000.0, 960.0));
    assert!(has_system_message(
        &drain(&mut rx),
        sm_ids::ARCANE_SHIELD_S1_DECREASED_YOUR_MP_INSTEAD_OF_HP
    ));
}

/// When MP cannot cover its part, MP empties, the shield drops, and HP takes
/// what MP lacked.
#[test]
fn arcane_shield_breaks_when_mp_runs_out() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(1556, 5));
    set_pools(&mut world, PLAYER, 5000.0, 10.0);
    drain(&mut rx);
    crate::game_loop::combat::player_receive_damage(&mut world, PLAYER, MOB, 100.0);
    // Dropping the shield recomputes the max pools, so read HP off the
    // recomputed max rather than the hand-set one.
    let max_hp = f64::from(
        world
            .objects
            .get_component::<Vitals>(&PLAYER)
            .unwrap()
            .max_hp,
    );
    assert_eq!(pools(&world, PLAYER), (max_hp.min(5000.0) - 30.0, 0.0));
    assert!(has_system_message(
        &drain(&mut rx),
        sm_ids::MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING
    ));
    assert!(
        !world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .unwrap()
            .0
            .iter()
            .any(|b| b.skill_id == 1556)
    );
}

/// Shelter 47310 (`TransferDamageToPlayer 50`), cast by a party mate: half
/// the hit goes to the caster, split by the caster's mates in range, and the
/// link ends with the buff.
#[test]
fn shelter_sends_half_the_damage_to_its_caster() {
    use crate::model::components::combat::TransferDamageTo;
    let (mut world, mut rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    put_in_party(&mut world, OTHER, PLAYER);
    let shelter = skill(47310, 1);
    // The buff-exit hook resolves the skill through the world's data.
    learn_skill(&mut world, OTHER, &shelter);
    apply_skill_effects(&mut world, OTHER, PLAYER, &shelter);
    assert_eq!(
        world
            .objects
            .get_component::<TransferDamageTo>(&PLAYER)
            .map(|t| t.0),
        Some(OTHER)
    );
    set_pools(&mut world, PLAYER, 5000.0, 0.0);
    set_pools(&mut world, OTHER, 5000.0, 0.0);
    crate::game_loop::combat::player_receive_damage(&mut world, PLAYER, MOB, 100.0);
    assert_eq!(pools(&world, PLAYER).0, 4950.0);
    assert_eq!(pools(&world, OTHER).0, 4950.0);

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 47310);
    assert!(!world.objects.has_component::<TransferDamageTo>(&PLAYER));
    let (hp, other_hp) = (pools(&world, PLAYER).0, pools(&world, OTHER).0);
    crate::game_loop::combat::player_receive_damage(&mut world, PLAYER, MOB, 40.0);
    assert_eq!(hp - pools(&world, PLAYER).0, 40.0);
    assert_eq!(pools(&world, OTHER).0, other_hp);
}

/// The exp/sp/pet-exp pumps are `AbstractStatAddEffect`s on their bonus
/// stats.
#[test]
fn exp_and_sp_modifiers_parse_onto_their_bonus_stats() {
    use crate::model::stats::{Stat, StatModifierType};
    for (id, stat, amount) in [
        (4647, Stat::BonusExp, 200.0),
        (4647, Stat::BonusSp, 200.0),
        (40251, Stat::BonusExpPet, 30.0),
        (59853, Stat::EnchantRate, 1.0),
    ] {
        assert!(
            skill(id, 1).effects.iter().any(|e| matches!(
                e,
                SkillEffect::StatModifier(m)
                    if m.stat == stat && m.amount == amount && m.mode == StatModifierType::Diff
            )),
            "{id} carries {stat:?} {amount}"
        );
    }
}

/// `getExpBonusMultiplier` / `getSpBonusMultiplier` each read their own
/// stat, and `MaxExpBonus` clamps when positive.
#[test]
fn bonus_exp_and_sp_feed_their_own_multipliers() {
    use crate::game_loop::character::vitality::{exp_bonus_multiplier, sp_bonus_multiplier};
    use crate::model::stats::Stat;
    let (mut world, _rx) = world();
    let (exp0, sp0) = (
        exp_bonus_multiplier(&world, PLAYER),
        sp_bonus_multiplier(&world, PLAYER),
    );
    set_add_modifier(&mut world, PLAYER, Stat::BonusExp, 30.0);
    assert!((exp_bonus_multiplier(&world, PLAYER) - (exp0 + 0.3)).abs() < 1e-12);
    assert_eq!(sp_bonus_multiplier(&world, PLAYER), sp0);
    world.cfg.character.max_bonus_exp = 1.1;
    assert_eq!(exp_bonus_multiplier(&world, PLAYER), 1.1);
}

/// The first `ReplaceSkillBySkill` of a dist skill: `(existing, replacement)`.
fn first_replace(skill: &Skill) -> (i32, i32) {
    skill
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::ReplaceSkillBySkill {
                existing_id,
                replacement_id,
                ..
            } => Some((*existing_id, *replacement_id)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{} carries no ReplaceSkillBySkill", skill.id))
}

fn book_level(world: &World, oid: i32, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&oid)
        .unwrap()
        .0
        .get(&id)
        .copied()
}

fn replace_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = world();
    world.data = dist::game_data_owned();
    (world, rx)
}

/// A buff carrier (Shadow Veil 398): while it is on, the original leaves the
/// book for the replacement at the original's level, casts of the original's
/// id are redirected, the skill list keeps showing the original's id, and
/// the save writes the original's row. Its expiry swaps back.
#[test]
fn a_buff_replaces_a_skill_while_it_is_on() {
    use crate::game_loop::skills::replace::{original_skill, replacement_skill};
    let (mut world, _rx) = replace_world();
    let veil = skill(398, 2);
    let (existing, replacement) = first_replace(&veil);
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(existing, 2);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &veil);
    assert_eq!(book_level(&world, PLAYER, existing), None);
    assert_eq!(book_level(&world, PLAYER, replacement), Some(2));
    assert_eq!(replacement_skill(&world, PLAYER, existing), replacement);
    assert_eq!(original_skill(&world, PLAYER, replacement), existing);

    let list = crate::game_loop::helpers::skill_list_packet(&world, PLAYER, 0).unwrap();
    let has_id = |id: i32| list.windows(4).any(|w| w == id.to_le_bytes());
    assert!(has_id(existing) && !has_id(replacement));
    let saved = crate::game_loop::net::build_save_data(&world, PLAYER).unwrap();
    assert!(
        saved
            .skills
            .iter()
            .any(|&(id, lvl, _)| id == existing && lvl == 2)
    );
    assert!(!saved.skills.iter().any(|&(id, ..)| id == replacement));

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 398);
    assert_eq!(book_level(&world, PLAYER, existing), Some(2));
    assert_eq!(book_level(&world, PLAYER, replacement), None);
    assert_eq!(replacement_skill(&world, PLAYER, existing), existing);
}

/// A passive carrier (Aegis 316) swaps on the pump and back when it is
/// removed.
#[test]
fn a_passive_replaces_a_skill_until_it_is_removed() {
    let (mut world, _rx) = replace_world();
    let aegis_level = (1..=2)
        .find(|&l| {
            skill(316, l)
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::ReplaceSkillBySkill { .. }))
        })
        .unwrap();
    let (existing, replacement) = first_replace(&skill(316, aegis_level));
    {
        let book = &mut world
            .objects
            .get_component_mut::<SkillBook>(&PLAYER)
            .unwrap()
            .0;
        book.insert(existing, 1);
        book.insert(316, aegis_level);
    }
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(book_level(&world, PLAYER, existing), None);
    assert_eq!(book_level(&world, PLAYER, replacement), Some(1));

    crate::game_loop::skills::remove_player_skill(&mut world, PLAYER, 316);
    assert_eq!(book_level(&world, PLAYER, existing), Some(1));
    assert_eq!(book_level(&world, PLAYER, replacement), None);
}

/// A self buff with an `abnormalTime` of 1200 s.
fn long_buff(id: i32, abnormal_type: &str) -> Skill {
    Skill {
        id,
        level: 1,
        is_continuous: true,
        abnormal_type: abnormal_type.into(),
        abnormal_level: 1,
        abnormal_time: 1200,
        effects: vec![SkillEffect::Lucky],
        ..Default::default()
    }
}

/// The swap carries a buff of the outgoing skill over to the incoming one
/// only past 2000 s (a 1200 s buff doubled by Skill Mastery), and restarts
/// it at that full duration.
#[test]
fn a_long_buff_of_the_swapped_out_skill_carries_over() {
    use crate::model::components::skills::Buffs;
    const ORIGINAL: i32 = 99_701;
    const REPLACEMENT: i32 = 99_702;
    const CARRIER: i32 = 99_703;
    for long in [false, true] {
        let (mut world, _rx) = replace_world();
        for s in [
            long_buff(ORIGINAL, "TEST_ORIGINAL"),
            long_buff(REPLACEMENT, "TEST_REPLACEMENT"),
            Skill {
                abnormal_time: 60,
                effects: vec![SkillEffect::ReplaceSkillBySkill {
                    existing_id: ORIGINAL,
                    existing_level: 1,
                    replacement_id: REPLACEMENT,
                    replacement_level: 0,
                }],
                ..long_buff(CARRIER, "TEST_CARRIER")
            },
        ] {
            world.data.skill_data.insert_for_test(s);
        }
        world
            .objects
            .get_component_mut::<SkillBook>(&PLAYER)
            .unwrap()
            .0
            .insert(ORIGINAL, 1);
        let get = |world: &World, id: i32| world.data.skill_data.get(id, 1).cloned().unwrap();
        let original = get(&world, ORIGINAL);
        apply_skill_effects(&mut world, PLAYER, PLAYER, &original);
        if long {
            let buffs = &mut world.objects.get_component_mut::<Buffs>(&PLAYER).unwrap().0;
            let b = buffs.iter_mut().find(|b| b.skill_id == ORIGINAL).unwrap();
            b.abnormal_time = 2400;
        }

        let carrier = get(&world, CARRIER);
        apply_skill_effects(&mut world, PLAYER, PLAYER, &carrier);

        let buffs = &world.objects.get_component::<Buffs>(&PLAYER).unwrap().0;
        assert!(
            !buffs.iter().any(|b| b.skill_id == ORIGINAL),
            "it stops with its skill"
        );
        let carried = buffs.iter().find(|b| b.skill_id == REPLACEMENT);
        if long {
            let b = carried.expect("carried over");
            assert_eq!(b.abnormal_time, 2400);
            assert_eq!(b.expires_at_tick, world.tick + 24_000);
        } else {
            assert!(carried.is_none(), "1200 s is not over 2000");
        }
    }
}

/// Master of Combat 430/3 replaces **itself** with 88638. Java removes the
/// original through `removeSkill`, whose `stopSkillEffects` runs the same
/// passive's `onExit`: that puts 430 back at the replacement's level — 1,
/// `getSkill(88638, 3)` having fallen back to 88638's only level — and drops
/// 88638. Ported as written.
#[test]
fn master_of_combat_three_falls_back_to_level_one() {
    let (mut world, _rx) = replace_world();
    assert_eq!(first_replace(&skill(430, 3)), (430, 88638));
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(430, 3);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(book_level(&world, PLAYER, 430), Some(1));
    assert_eq!(book_level(&world, PLAYER, 88638), None);
}

fn base_of(world: &World, oid: i32) -> model::components::stats::BaseStats {
    *world
        .objects
        .get_component::<model::components::stats::BaseStats>(&oid)
        .unwrap()
}

/// `StatUp` parses one stat or a `,` list onto the `STAT_*` stats, as a flat
/// add whatever its `<mode>`.
#[test]
fn stat_up_parses_onto_the_base_stats() {
    use model::stats::Stat;
    let added = |s: &Skill| -> Vec<(Stat, f64)> {
        s.effects
            .iter()
            .filter_map(|e| match e {
                SkillEffect::StatModifier(m)
                    if m.mode == model::stats::StatModifierType::Diff
                        && matches!(
                            m.stat,
                            Stat::StatStr
                                | Stat::StatDex
                                | Stat::StatCon
                                | Stat::StatInt
                                | Stat::StatWit
                                | Stat::StatMen
                        ) =>
                {
                    Some((m.stat, m.amount))
                }
                _ => None,
            })
            .collect()
    };
    // Gludio Territory Benefaction 848: STR +1 and INT +1.
    assert_eq!(
        added(&skill(848, 1)),
        vec![(Stat::StatStr, 1.0), (Stat::StatInt, 1.0)]
    );
    // Blessing of Light 48933: all six +1 from one effect (besides its other
    // stats).
    assert_eq!(
        added(&skill(48933, 1)),
        [
            Stat::StatStr,
            Stat::StatInt,
            Stat::StatDex,
            Stat::StatWit,
            Stat::StatCon,
            Stat::StatMen,
        ]
        .map(|s| (s, 1.0))
        .to_vec()
    );
}

/// A `StatUp` buff moves the finalized base stats — and what they feed — and
/// they fall back when it ends.
#[test]
fn stat_up_buff_raises_the_base_stats_while_it_is_on() {
    let (mut world, _rx) = world();
    let blessing = skill(48933, 1);
    world.data.skill_data.insert_for_test(blessing.clone());
    let before = base_of(&world, PLAYER);
    let p_atk = |w: &World| {
        w.objects
            .get_component::<model::components::stats::CombatStats>(&PLAYER)
            .unwrap()
            .p_atk
    };
    let atk_before = p_atk(&world);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &blessing);
    let during = base_of(&world, PLAYER);
    assert_eq!(during.str_, before.str_ + 1);
    assert_eq!(during.men, before.men + 1);
    assert!(p_atk(&world) > atk_before, "STR feeds P. Atk");

    crate::game_loop::skills::effects::expire_buffs_where(&mut world, PLAYER, |_, b| {
        b.skill_id == 48933
    });
    assert_eq!(base_of(&world, PLAYER), before);
    assert_eq!(p_atk(&world), atk_before);
}

/// `BaseStatFinalizer` validates to `1..=200`.
#[test]
fn base_stats_are_clamped_once_modified() {
    use model::stats::Stat;
    let mut mods = model::components::stats::StatModifiers::default();
    mods.add.insert(Stat::StatStr, 500.0);
    mods.add.insert(Stat::StatDex, -500.0);
    let mut base = model::components::stats::BaseStats::composed([40, 30, 40, 20, 10, 20]);
    base.refinalize(&mods);
    assert_eq!((base.str_, base.dex, base.con), (200, 1, 40));
}

fn buffed(world: &World, oid: i32, skill_id: i32) -> bool {
    crate::game_loop::abnormal::has_buff(world, oid, skill_id)
}

/// Magic Circle Cancel (47456) takes Magic Circle (47455) off by id.
#[test]
fn dispel_by_skill_id_removes_that_skills_buff() {
    let (mut world, _rx) = world();
    let circle = skill(47455, 4);
    world.data.skill_data.insert_for_test(circle.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &circle);
    assert!(buffed(&world, PLAYER, 47455));

    let cancel = skill(47456, 1);
    assert!(matches!(
        cancel.effects.as_slice(),
        [SkillEffect::DispelBySkillId {
            skill_id: 47455,
            rate: 100
        }]
    ));
    apply_skill_effects(&mut world, PLAYER, PLAYER, &cancel);
    assert!(!buffed(&world, PLAYER, 47455));
}

/// Below 100 `rate`, Java returns when `calcCancelSuccess` *succeeds*:
/// `rate + levelGap·2 + RESIST_DISPEL_BUFF(1)` against `Rnd.get(100)`.
#[test]
fn dispel_by_skill_id_keeps_the_buff_on_a_successful_cancel_roll() {
    let (mut world, _rx) = world();
    let circle = skill(47455, 4);
    world.data.skill_data.insert_for_test(circle.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &circle);
    let mut cancel = skill(47456, 1);
    cancel.effects = vec![SkillEffect::DispelBySkillId {
        skill_id: 47455,
        rate: 50,
    }];
    // Each cast first draws the magic-crit roll (999: no crit). Same level:
    // chance 51, so a roll of 50 succeeds and the buff stays.
    world.force_rolls([999, 50]);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &cancel);
    assert!(buffed(&world, PLAYER, 47455));
    // 51 fails the roll, and the dispel goes through.
    world.force_rolls([999, 51]);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &cancel);
    assert!(!buffed(&world, PLAYER, 47455));
}

/// Blade Assault (47657) is A1 with no abnormal time, so Java never starts its
/// `AbnormalTimeChangeBySkillId`; the effect builds to nothing.
#[test]
fn abnormal_time_change_by_skill_id_is_inert_on_its_one_carrier() {
    let blade = skill(47657, 1);
    assert!(
        !blade
            .effects
            .iter()
            .any(|e| format!("{e:?}").contains("AbnormalTime")),
        "{:?}",
        blade.effects
    );
}

const GLOBE_SKILL: i32 = 88210;
const GLOBE_NPC: i32 = 17003;
const ELEMENTAL_ENERGY: i32 = 88228;
const ELEMENTAL_SPEED: i32 = 88281;

/// The Globe's world: its template and the buff it pulses.
fn globe_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = world();
    let npcs = dist::npcs();
    world
        .data
        .npc_data
        .insert_for_test(npcs.get(GLOBE_NPC).expect("Elemental Globe").clone());
    world
        .data
        .skill_data
        .insert_for_test(skill(ELEMENTAL_ENERGY, 1));
    (world, rx)
}

fn recall(world: &World) -> Option<i32> {
    crate::game_loop::servitor::recall_creature(world, PLAYER)
}

/// Summon Elemental Globe parses its Essence `SummonNpc` params, and
/// Elemental Speed its recall target, condition and dash.
#[test]
fn the_globe_and_elemental_speed_parse() {
    let globe = skill(GLOBE_SKILL, 1);
    let Some(SkillEffect::SummonNpc {
        npc_id, options, ..
    }) = globe.effects.first()
    else {
        panic!("{:?}", globe.effects);
    };
    assert_eq!(*npc_id, GLOBE_NPC);
    assert!(options.single_instance && options.summon_on_target && !options.random_offset);
    assert_eq!(options.skill_delay, 4500);
    assert_eq!(options.skills, vec![(ELEMENTAL_ENERGY, 1)]);

    let speed = skill(ELEMENTAL_SPEED, 1);
    assert_eq!(speed.target_type, TargetType::RecallCreature);
    assert!(
        speed
            .conditions
            .iter()
            .any(|c| matches!(c, SkillCondition::HasRecallCreature))
    );
    assert!(matches!(
        speed.effects.as_slice(),
        [SkillEffect::TeleportToSummon { summon_id: 0, max_distance }] if *max_distance == 800.0
    ));
}

/// The Globe becomes the recall creature beside the servitor slot, Elemental
/// Speed's target and condition follow it, and it goes after 16 s.
#[test]
fn the_globe_is_the_recall_creature_until_it_despawns() {
    let (mut world, _rx) = globe_world();
    let speed = skill(ELEMENTAL_SPEED, 1);
    let has_recall = [SkillCondition::HasRecallCreature];
    assert!(!check_for_test(&world, PLAYER, PLAYER, &has_recall));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(GLOBE_SKILL, 1));
    let globe = recall(&world).expect("the Globe is the recall creature");
    assert_eq!(
        crate::game_loop::servitor::servitor_of(&world, PLAYER),
        None
    );
    assert_eq!(
        crate::game_loop::servitor::extra_servitors(&world, PLAYER),
        vec![globe]
    );
    assert_eq!(pos(&world, globe).x, pos(&world, PLAYER).x);
    assert!(check_for_test(&world, PLAYER, PLAYER, &has_recall));
    let player = world
        .objects
        .get_component::<Player>(&PLAYER)
        .unwrap()
        .clone();
    let at = pos(&world, PLAYER);
    assert_eq!(
        resolve_cast_target(&world, &player, &at, None, &speed, false, false),
        Ok(globe)
    );

    advance_ticks(&mut world, 160);
    assert_eq!(recall(&world), None);
    assert!(!world.objects.has_component::<model::npc::Npc>(&globe));
    assert_eq!(
        resolve_cast_target(&world, &player, &at, None, &speed, false, false),
        Err(sm_ids::INVALID_TARGET)
    );
}

/// `singleInstance` unsummons the earlier Globe; its old timer still clears
/// the recall creature, as in Java.
#[test]
fn a_second_globe_replaces_the_first() {
    let (mut world, _rx) = globe_world();
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(GLOBE_SKILL, 1));
    let first = recall(&world).unwrap();
    advance_ticks(&mut world, 50);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(GLOBE_SKILL, 1));
    let second = recall(&world).unwrap();
    assert_ne!(first, second);
    assert!(!world.objects.has_component::<model::npc::Npc>(&first));
    assert_eq!(
        crate::game_loop::servitor::extra_servitors(&world, PLAYER),
        vec![second]
    );
    // The first Globe's 16 s timer.
    advance_ticks(&mut world, 115);
    assert_eq!(recall(&world), None);
    assert!(world.objects.has_component::<model::npc::Npc>(&second));
}

/// A second after it lands, the Globe casts Elemental Energy (instant HP
/// and MP) on a player within 300, and again every 4.5 s. It holds no buff,
/// so every run casts.
#[test]
fn the_globe_pulses_elemental_energy() {
    let (mut world, _rx) = globe_world();
    let hp = |w: &World| {
        w.objects
            .get_component::<model::components::stats::Vitals>(&PLAYER)
            .unwrap()
            .cur_hp
    };
    world
        .objects
        .get_component_mut::<model::components::stats::Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = 1.0;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(GLOBE_SKILL, 1));
    advance_ticks(&mut world, 9);
    assert_eq!(hp(&world), 1.0);
    advance_ticks(&mut world, 1);
    assert!(hp(&world) > 1.0);

    world
        .objects
        .get_component_mut::<model::components::stats::Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = 1.0;
    advance_ticks(&mut world, 44);
    assert_eq!(hp(&world), 1.0);
    advance_ticks(&mut world, 1);
    assert!(hp(&world) > 1.0);
}

/// Elemental Speed puts the caster 25 behind the Globe, unless it is 800 or
/// more away.
#[test]
fn elemental_speed_dashes_to_the_globe() {
    let (mut world, _rx) = globe_world();
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(GLOBE_SKILL, 1));
    let globe = recall(&world).unwrap();
    let g = pos(&world, globe);
    let speed = skill(ELEMENTAL_SPEED, 1);

    crate::game_loop::space::position::set_position(&mut world, PLAYER, (g.x + 900, g.y, g.z));
    apply_skill_effects(&mut world, PLAYER, globe, &speed);
    assert_eq!(pos(&world, PLAYER).x, g.x + 900, "out of range");

    crate::game_loop::space::position::set_position(&mut world, PLAYER, (g.x + 500, g.y, g.z));
    apply_skill_effects(&mut world, PLAYER, globe, &speed);
    let p = pos(&world, PLAYER);
    // Heading 0 flipped: 25 along -x.
    assert_eq!((p.x, p.y), (g.x - 25, g.y));
}

/// `SummonStatus.reduceHp`: with no party, a servitor the owner sheltered
/// sends half its damage to the owner.
#[test]
fn a_sheltered_servitor_sends_half_its_damage_to_its_owner() {
    const SERVITOR_NPC: i32 = 14001;
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let mut t = crate::data::npc_data::default_template(SERVITOR_NPC);
    t.type_name = "Servitor".into();
    t.base_hp_max = 5000.0;
    world.data.npc_data.insert_for_test(t);
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, PLAYER, SERVITOR_NPC, 0, 0, 0, 0)
            .expect("servitor");
    let shelter = skill(47310, 1);
    learn_skill(&mut world, PLAYER, &shelter);
    apply_skill_effects(&mut world, PLAYER, servitor, &shelter);
    set_pools(&mut world, PLAYER, 5000.0, 0.0);
    let servitor_hp = |w: &World| {
        w.objects
            .get_component::<model::components::stats::Vitals>(&servitor)
            .unwrap()
            .cur_hp
    };
    let before = servitor_hp(&world);
    crate::game_loop::combat::npc_receive_damage(
        &mut world,
        servitor,
        MOB,
        100.0,
        crate::game_loop::combat::DamageHit::default(),
    );
    assert_eq!(pools(&world, PLAYER).0, 4950.0);
    assert_eq!(before - servitor_hp(&world), 50.0);
}

/// The Essence params of `PhysicalDamage`, `CallSkill` and `KnockBack`.
#[test]
fn the_drifted_params_parse() {
    let repeat = |id: i32| match skill(id, 1).effects.as_slice() {
        [
            SkillEffect::PhysicalDamage {
                repeat_count,
                chance_to_repeat,
                ..
            },
            ..,
        ] => (*repeat_count, *chance_to_repeat),
        other => panic!("{other:?}"),
    };
    assert_eq!(repeat(716), (2, 0)); // Phoenix Flame
    assert_eq!(repeat(87311), (2, 50)); // Enhanced Blow

    // Dance of Medusa +1001 calls 89028 on the same route.
    let medusa = dist::skills()
        .get_enchanted(367, 4, 1001)
        .cloned()
        .expect("367/4/1001");
    assert!(
        medusa.effects.iter().any(|e| matches!(
            e,
            SkillEffect::CallSkill {
                skill_id: 89028,
                skill_sub_level: 1001,
                ..
            }
        )),
        "{:?}",
        medusa.effects
    );
    // Storm Arrow Rain calls 47634 only on a 47631 target.
    assert!(skill(47408, 1).effects.iter().any(|e| matches!(
        e,
        SkillEffect::CallSkill { skill_id: 47634, checks, .. } if checks.affected_by == [47631]
    )));
    // Dark Wind's knock-down flies at 400.
    assert!(skill(15235, 1).effects.iter().any(|e| matches!(
        e,
        SkillEffect::KnockBack { knock_down: true, timing, chance: 100, .. } if timing.speed == 400
    )));
}

/// `repeatCount` hits again after one defence roll; past the first, each
/// repeat needs a `chanceToRepeat` roll.
#[test]
fn physical_damage_repeats() {
    // Every roll the cast makes is forced to `roll` when one is given.
    let hits = |repeat_count: i32, chance_to_repeat: i32, roll: Option<i32>| {
        let (mut world, mut rx) = world();
        spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
        set_pools(&mut world, MOB, 1_000_000.0, 0.0);
        drain(&mut rx);
        let mut s = skill(716, 1);
        if let Some(SkillEffect::PhysicalDamage {
            repeat_count: r,
            chance_to_repeat: c,
            ..
        }) = s.effects.first_mut()
        {
            (*r, *c) = (repeat_count, chance_to_repeat);
        }
        if let Some(roll) = roll {
            world.force_rolls([roll; 64]);
        }
        apply_skill_effects(&mut world, PLAYER, MOB, &s);
        hits_in(&drain(&mut rx))
    };
    assert_eq!(hits(1, 0, None), 1);
    assert_eq!(hits(3, 0, None), 3);
    // `Rnd.get(100) >= chanceToRepeat` stops the repeats.
    assert_eq!(hits(3, 50, Some(50)), 1);
    assert_eq!(hits(3, 50, Some(49)), 3);
}

/// `isAffectedBySkillId`: `CallSkill` casts only on an effected carrying
/// every listed skill.
#[test]
fn call_skill_needs_its_affected_by_skill() {
    let (mut world, _rx) = world();
    let blessing = skill(48933, 1);
    let circle = skill(47455, 4);
    world.data.skill_data.insert_for_test(blessing);
    world.data.skill_data.insert_for_test(circle.clone());
    let mut carrier = skill(47408, 1);
    carrier.effects = vec![SkillEffect::CallSkill {
        skill_id: 48933,
        skill_level: 1,
        skill_sub_level: 0,
        skill_level_scale_to: 0,
        chance: 100,
        checks: model::skill::effects::CallSkillChecks {
            affected_by: vec![47455],
            ..Default::default()
        },
    }];
    let blessed = |w: &World| crate::game_loop::abnormal::has_buff(w, PLAYER, 48933);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &carrier);
    advance_ticks(&mut world, 50);
    assert!(!blessed(&world));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &circle);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &carrier);
    advance_ticks(&mut world, 50);
    assert!(blessed(&world));
}

fn gated(s: &Skill) -> Vec<(model::stats::Stat, f64, model::skill::effects::PumpGate)> {
    s.effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => m.gate.map(|g| (m.stat, m.amount, g)),
            _ => None,
        })
        .collect()
}

fn stat_add(world: &World, stat: model::stats::Stat) -> f64 {
    world
        .objects
        .get_component::<model::components::stats::StatModifiers>(&PLAYER)
        .unwrap()
        .add
        .get(&stat)
        .copied()
        .unwrap_or(0.0)
}

/// A passive carrying only `effect`.
fn gated_passive(id: i32, effect: model::skill::effects::StatModifierEffect) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: model::skill::target::OperateType::Passive,
        effects: vec![SkillEffect::StatModifier(effect)],
        ..Default::default()
    }
}

/// The `StatAddFor*` family parses into gated flat adds: Extended Life
/// (45271) one per level 85–99, Mana Gain (1460) five lines from 2500 to
/// 15000 max MP, Power of Intelligence (87016) three INT bands.
#[test]
fn stat_add_for_effects_parse_into_gates() {
    use model::skill::effects::PumpGate;
    use model::stats::Stat;
    let life = gated(&skill(45271, 1));
    assert_eq!(life.len(), 15);
    assert_eq!(life[0], (Stat::MaxHp, 500.0, PumpGate::Level(85)));
    assert_eq!(life[14], (Stat::MaxHp, 780.0, PumpGate::Level(99)));
    let mana = gated(&skill(1460, 1));
    assert_eq!(mana.len(), 5);
    assert_eq!(mana[0], (Stat::AccuracyMagic, 1.0, PumpGate::MaxMp(2500)));
    assert_eq!(mana[4], (Stat::AccuracyMagic, 5.0, PumpGate::MaxMp(15000)));
    let int_band = |min, max| PumpGate::StatRange {
        stat: Stat::StatInt,
        min,
        max,
    };
    assert_eq!(
        gated(&skill(87016, 1)),
        vec![
            (Stat::PhysicalAttack, 200.0, int_band(65, 77)),
            (Stat::PhysicalAttack, 1000.0, int_band(78, 90)),
            (Stat::PhysicalAttack, 3000.0, int_band(91, i32::MAX)),
        ]
    );
}

/// Extended Life counts only at its listed levels, and a level change
/// refolds it on the next stat pump with no buff change in between.
#[test]
fn stat_add_for_level_follows_the_level() {
    use model::stats::Stat;
    let (mut world, _rx) = world();
    let life = skill(45271, 1);
    world.data.skill_data.insert_for_test(life.clone());
    let set_level = |world: &mut World, level| {
        world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
            .level = level;
    };
    set_level(&mut world, 84);
    learn_skill(&mut world, PLAYER, &life);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(stat_add(&world, Stat::MaxHp), 0.0, "level 84 isn't listed");

    set_level(&mut world, 86);
    crate::game_loop::stats::stat_pump::run(&mut world, PLAYER);
    assert_eq!(stat_add(&world, Stat::MaxHp), 520.0);
    let max_hp = world
        .objects
        .get_component::<model::components::stats::Vitals>(&PLAYER)
        .unwrap()
        .max_hp;
    set_level(&mut world, 87);
    crate::game_loop::stats::stat_pump::run(&mut world, PLAYER);
    assert_eq!(stat_add(&world, Stat::MaxHp), 540.0);
    assert!(
        world
            .objects
            .get_component::<model::components::stats::Vitals>(&PLAYER)
            .unwrap()
            .max_hp
            > max_hp,
        "the bar follows"
    );
}

/// A `StatAddForStat` band reads the finished INT, so an INT buff that
/// lifts it into the band turns the bonus on, and ending it turns it off.
#[test]
fn stat_add_for_stat_reads_the_buffed_stat() {
    use model::skill::effects::{PumpGate, StatModifierEffect};
    use model::stats::Stat;
    let (mut world, _rx) = world();
    let int_now = base_of(&world, PLAYER).int_;
    let band = gated_passive(
        990_001,
        StatModifierEffect {
            stat: Stat::PhysicalAttack,
            amount: 200.0,
            gate: Some(PumpGate::StatRange {
                stat: Stat::StatInt,
                min: int_now + 1,
                max: i32::MAX,
            }),
            ..Default::default()
        },
    );
    world.data.skill_data.insert_for_test(band.clone());
    learn_skill(&mut world, PLAYER, &band);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(stat_add(&world, Stat::PhysicalAttack), 0.0);

    // Blessing of Light: all six base stats +1, besides its own P. Atk.
    let blessing = skill(48933, 1);
    let own_p_atk: f64 = blessing
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m)
                if m.stat == Stat::PhysicalAttack
                    && m.mode == model::stats::StatModifierType::Diff =>
            {
                Some(m.amount)
            }
            _ => None,
        })
        .sum();
    world.data.skill_data.insert_for_test(blessing.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &blessing);
    assert_eq!(
        stat_add(&world, Stat::PhysicalAttack),
        own_p_atk + 200.0,
        "INT +1 is in the band"
    );

    crate::game_loop::skills::effects::expire_buffs_where(&mut world, PLAYER, |_, b| {
        b.skill_id == 48933
    });
    assert_eq!(stat_add(&world, Stat::PhysicalAttack), 0.0);
}

/// `StatAddForMp` counts at or above its max-MP line, and the line reads the
/// max MP the same passives raise.
#[test]
fn stat_add_for_mp_needs_the_max_mp() {
    use model::skill::effects::{PumpGate, StatModifierEffect};
    use model::stats::Stat;
    let (mut world, _rx) = world();
    // The fixture's bar isn't the finalizer's; settle it first.
    crate::game_loop::skills::effects::recompute_max_vitals(&mut world, PLAYER);
    let max_mp = world
        .objects
        .get_component::<model::components::stats::Vitals>(&PLAYER)
        .unwrap()
        .max_mp;
    let line = |id, mp| {
        gated_passive(
            id,
            StatModifierEffect {
                stat: Stat::AccuracyMagic,
                amount: 1.0,
                gate: Some(PumpGate::MaxMp(mp)),
                ..Default::default()
            },
        )
    };
    let reached = line(990_002, max_mp);
    let missed = line(990_003, max_mp + 1);
    for s in [&reached, &missed] {
        world.data.skill_data.insert_for_test(s.clone());
        learn_skill(&mut world, PLAYER, s);
    }
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(
        stat_add(&world, Stat::AccuracyMagic),
        1.0,
        "only the line reached"
    );

    // +1 max MP reaches the second line.
    let mana = gated_passive(
        990_004,
        StatModifierEffect {
            stat: Stat::MaxMp,
            amount: 1.0,
            ..Default::default()
        },
    );
    world.data.skill_data.insert_for_test(mana.clone());
    learn_skill(&mut world, PLAYER, &mana);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, PLAYER);
    assert_eq!(stat_add(&world, Stat::AccuracyMagic), 2.0);
}

/// `ReuseSkillById` cuts a running cooldown by its amount, or clears it at 0.
#[test]
fn reuse_skill_by_id_cuts_or_clears_the_cooldown() {
    use model::components::skills::Reuses;
    let (mut world, _rx) = world();
    let target = Skill {
        id: 990_005,
        level: 1,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(target.clone());
    learn_skill(&mut world, PLAYER, &target);
    let now = world.tick;
    let mut map = std::collections::HashMap::new();
    map.insert(
        target.reuse_key(),
        model::SkillReuse {
            skill_level: 1,
            until_tick: now + 100,
            total_ms: 10_000,
        },
    );
    world.objects.add_components(&PLAYER, Reuses(map));
    let until = |world: &World| {
        world
            .objects
            .get_component::<Reuses>(&PLAYER)
            .unwrap()
            .0
            .get(&target.reuse_key())
            .map(|r| r.until_tick)
    };

    let cut = |amount| SkillEffect::ReuseSkillById {
        skill_id: 990_005,
        amount,
    };
    let carrier = |effect| Skill {
        id: 990_006,
        level: 1,
        effects: vec![effect],
        ..Default::default()
    };
    apply_skill_effects(&mut world, PLAYER, PLAYER, &carrier(cut(3_000)));
    assert_eq!(until(&world), Some(now + 70), "10 s less 3 s");
    apply_skill_effects(&mut world, PLAYER, PLAYER, &carrier(cut(0)));
    assert_eq!(until(&world), None, "cleared");

    // Shadow Step: Assault (47340) carries one.
    assert!(
        skill(47340, 1)
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::ReuseSkillById { .. }))
    );
}

/// The `C1 has inflicted S3 damage on C2` messages among `pkts`: one per hit.
fn hits_in(pkts: &[Vec<u8>]) -> usize {
    pkts.iter()
        .filter(|p| {
            p.first() == Some(&server_packets::opcodes::SYSTEM_MESSAGE)
                && sm_id(p) == sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2
        })
        .count()
}

/// Lands `abnormal_type` on `oid` as a self-applied 30 s root.
fn plant_abnormal(world: &mut World, oid: i32, abnormal_type: &str) {
    let marker = Skill {
        id: 99_100,
        level: 1,
        is_continuous: true,
        abnormal_time: 30,
        abnormal_level: 1,
        abnormal_type: abnormal_type.into(),
        effects: vec![SkillEffect::Root],
        ..Default::default()
    };
    apply_skill_effects(world, oid, oid, &marker);
    assert!(crate::game_loop::skills::effects::has_any_abnormal(
        world,
        oid,
        &[abnormal_type.to_string()]
    ));
}

/// Fatal Slasher (45186): a `PhysicalDamage` behind its `chance` roll,
/// and nothing from a player under `SEAL_OF_DAMAGE`.
#[test]
fn additional_physical_damage_rolls_its_chance() {
    let slasher = skill(45186, 1);
    let [SkillEffect::AdditionalPhysicalDamage { chance, damage }] = slasher.effects.as_slice()
    else {
        panic!("{:?}", slasher.effects);
    };
    assert_eq!(*chance, 100);
    assert!(matches!(
        **damage,
        SkillEffect::PhysicalDamage { power, critical_chance, .. }
            if power == 7500.0 && critical_chance == 15.0
    ));

    let hits = |chance: i32, roll: Option<i32>, sealed: bool| {
        let (mut world, mut rx) = world();
        spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
        set_pools(&mut world, MOB, 1_000_000.0, 0.0);
        if sealed {
            plant_abnormal(&mut world, PLAYER, "SEAL_OF_DAMAGE");
        }
        drain(&mut rx);
        let mut s = slasher.clone();
        if let Some(SkillEffect::AdditionalPhysicalDamage { chance: c, .. }) = s.effects.first_mut()
        {
            *c = chance;
        }
        if let Some(roll) = roll {
            world.force_rolls([roll; 64]);
        }
        apply_skill_effects(&mut world, PLAYER, MOB, &s);
        hits_in(&drain(&mut rx))
    };
    assert_eq!(hits(100, None, false), 1);
    // `Rnd.get(100) < chance`.
    assert_eq!(hits(50, Some(49), false), 1);
    assert_eq!(hits(50, Some(50), false), 0);
    assert_eq!(hits(100, None, true), 0);
}

/// Sword Wave (15226)'s second effect: `calcMagicDam` only on a target
/// carrying `PD_DOWN`.
#[test]
fn magical_damage_by_abnormal_slot_needs_the_abnormal() {
    let mut wave = skill(15226, 1);
    wave.effects
        .retain(|e| matches!(e, SkillEffect::MagicalDamageByAbnormalSlot { .. }));
    let [SkillEffect::MagicalDamageByAbnormalSlot { power, abnormals }] = wave.effects.as_slice()
    else {
        panic!("{:?}", wave.effects);
    };
    assert_eq!(
        (*power, abnormals.as_slice()),
        (500.0, &["PD_DOWN".to_string()][..])
    );

    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    set_pools(&mut world, MOB, 1_000_000.0, 0.0);
    apply_skill_effects(&mut world, PLAYER, MOB, &wave);
    assert_eq!(pools(&world, MOB).0, 1_000_000.0);

    plant_abnormal(&mut world, MOB, "PD_DOWN");
    apply_skill_effects(&mut world, PLAYER, MOB, &wave);
    assert!(pools(&world, MOB).0 < 1_000_000.0);
}

/// Sayha's Blessing Scroll (40242): trigger-casts one of its five stat
/// blessings, picked by `Rnd.get(5)`.
#[test]
fn call_random_skill_casts_the_rolled_one() {
    let scroll = skill(40242, 1);
    let picks = [40243, 40244, 40245, 40246, 40247];
    assert!(matches!(
        scroll.effects.as_slice(),
        [SkillEffect::CallRandomSkill { skills }]
            if *skills == picks.map(|id| (id, 1)).to_vec()
    ));

    let (mut world, _rx) = world();
    for id in picks {
        world.data.skill_data.insert_for_test(skill(id, 1));
    }
    // The cast's own crit roll comes first: force every roll.
    world.force_rolls([2; 16]);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll);
    world.clear_forced_rolls();
    advance_ticks(&mut world, 50);
    let has = |id| crate::game_loop::abnormal::has_buff(&world, PLAYER, id);
    assert!(has(40245));
    assert!(picks.iter().filter(|&&id| id != 40245).all(|&id| !has(id)));
}

/// Chain Strike (10015): `delay` defaults to `speed`, `type` to
/// `WARP_FORWARD`.
#[test]
fn pull_back_parses() {
    let chain = skill(10015, 1);
    let pull = chain
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::PullBack { fly_type, timing } => Some((*fly_type, *timing)),
            _ => None,
        })
        .expect("PullBack");
    assert_eq!(pull.0, crate::enums::FlyType::WarpForward);
    assert_eq!(
        (pull.1.speed, pull.1.delay, pull.1.animation_speed),
        (600, 600, 0)
    );
}

fn hidden(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&oid)
        .is_some_and(|f| f.hidden)
}

/// Hide (922): invisible while it is up; a player targeting the hider loses
/// the selection and a monster hating them forgets. Visible again at the end.
#[test]
fn hide_makes_the_player_invisible_and_shakes_off_watchers() {
    use crate::model::components::combat::TargetRef;
    let (mut world, mut rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    world
        .objects
        .add_components(&OTHER, TargetRef(Some(PLAYER)));
    world
        .objects
        .get_component_mut::<crate::model::npc::AggroList>(&MOB)
        .unwrap()
        .0
        .insert(
            PLAYER,
            crate::model::npc::AggroInfo {
                hate: 100.0,
                damage: 0.0,
            },
        );
    let hide = skill(922, 1);
    world.data.skill_data.insert_for_test(hide.clone());
    assert!(hide.effects.iter().any(|e| matches!(e, SkillEffect::Hide)));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &hide);
    assert!(hidden(&world, PLAYER));
    assert_eq!(
        world
            .objects
            .get_component::<TargetRef>(&OTHER)
            .and_then(|t| t.0),
        None
    );
    assert!(
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&MOB)
            .unwrap()
            .0
            .is_empty()
    );

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 922);
    assert!(!hidden(&world, PLAYER));
}

/// Detection (933) strips `HIDE` off a hidden stranger, not off a clanmate.
#[test]
fn detection_reveals_a_hidden_stranger_only() {
    let (mut world, _rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    let hide = skill(922, 1);
    world.data.skill_data.insert_for_test(hide.clone());
    let detection = skill(933, 1);
    assert!(matches!(
        detection.effects.as_slice(),
        [SkillEffect::Detection]
    ));
    apply_skill_effects(&mut world, OTHER, OTHER, &hide);
    assert!(hidden(&world, OTHER));

    for oid in [PLAYER, OTHER] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = 7;
    }
    apply_skill_effects(&mut world, PLAYER, OTHER, &detection);
    assert!(hidden(&world, OTHER));

    world
        .objects
        .get_component_mut::<Player>(&OTHER)
        .unwrap()
        .clan_id = 8;
    apply_skill_effects(&mut world, PLAYER, OTHER, &detection);
    assert!(!hidden(&world, OTHER));
    assert!(!crate::game_loop::abnormal::has_buff(&world, OTHER, 922));
}

const SUMMON_UNICORN: i32 = 88291;
const UNICORN: i32 = 17000;

/// The dist's Summon Elemental Unicorn (88291) with the unicorn's template
/// and the skills its buff names.
fn unicorn_world() -> (World, UnboundedReceiver<bytes::Bytes>, Skill) {
    let (mut world, rx) = world();
    register_npc_hp(&mut world, UNICORN, "Guardian", 85, 4300.0);
    for id in [SUMMON_UNICORN, 88294] {
        world.data.skill_data.insert_for_test(skill(id, 1));
    }
    let summon = skill(SUMMON_UNICORN, 1);
    assert!(summon.effects.iter().any(|e| matches!(
        e,
        SkillEffect::SummonGuardian {
            npc_id: UNICORN,
            single_instance: true,
            ..
        }
    )));
    (world, rx, summon)
}

fn guardians(world: &World) -> Vec<i32> {
    crate::game_loop::skills::guardian::guardians_of(world, PLAYER)
}

/// 88291 spawns one unicorn that follows its owner and wears the owner's
/// buffs; a recast replaces it, and the buff's end takes it away.
#[test]
fn summon_guardian_spawns_a_follower_that_leaves_with_the_buff() {
    use crate::model::components::space::NpcFollow;
    use crate::model::components::summons::SummonerRef;
    let (mut world, _rx, summon) = unicorn_world();
    let wind_walk = skill(1204, 1);
    world.data.skill_data.insert_for_test(wind_walk.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &wind_walk);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [first] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    assert_eq!(
        world
            .objects
            .get_component::<SummonerRef>(&first)
            .map(|s| s.0),
        Some(PLAYER)
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcFollow>(&first)
            .map(|f| f.target_object_id),
        Some(PLAYER)
    );
    assert!(live_buffs(&world, first).contains(&1204));
    assert!(live_buffs(&world, PLAYER).contains(&SUMMON_UNICORN));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [second] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    assert_ne!(second, first);
    assert!(
        !world
            .objects
            .has_component::<crate::model::npc::Npc>(&first)
    );

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, SUMMON_UNICORN);
    assert!(guardians(&world).is_empty());
    assert!(
        !world
            .objects
            .has_component::<crate::model::npc::Npc>(&second)
    );
}

/// `thinkCombat`: past 400 the guardian drops its fight and follows again,
/// and it goes once its owner has left the world.
#[test]
fn a_guardian_leashes_to_its_owner_and_goes_with_them() {
    use crate::model::components::space::NpcFollow;
    let (mut world, _rx, summon) = unicorn_world();
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [g] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    world.objects.remove_component::<NpcFollow>(&g);
    world
        .objects
        .get_component_mut::<NpcAi>(&g)
        .unwrap()
        .intention = NpcIntention::Attack;
    crate::game_loop::space::position::set_position(&mut world, PLAYER, (1000, 0, 0));
    crate::game_loop::skills::guardian::handle_guardian_think(&mut world, g);
    assert_eq!(
        world
            .objects
            .get_component::<NpcFollow>(&g)
            .map(|f| f.target_object_id),
        Some(PLAYER)
    );
    assert_eq!(
        world.objects.get_component::<NpcAi>(&g).unwrap().intention,
        NpcIntention::Active
    );

    world.objects.remove_component::<Player>(&PLAYER);
    crate::game_loop::skills::guardian::handle_guardian_think(&mut world, g);
    assert!(!world.objects.has_component::<crate::model::npc::Npc>(&g));
}

/// Essence `CanSummon`: no summoning while a guardian is out.
#[test]
fn can_summon_refuses_while_a_guardian_is_out() {
    let (mut world, _rx, summon) = unicorn_world();
    assert!(check_for_test(
        &world,
        PLAYER,
        PLAYER,
        &[SkillCondition::CanSummon]
    ));
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    assert!(!check_for_test(
        &world,
        PLAYER,
        PLAYER,
        &[SkillCondition::CanSummon]
    ));
}

/// A guardian can be attacked by whoever may attack its owner, and may
/// attack any NPC itself.
#[test]
fn a_guardian_is_as_attackable_as_its_owner() {
    use crate::game_loop::combat::target::is_auto_attackable;
    let (mut world, mut rx, summon) = unicorn_world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    spawn_targeted_monster(&mut world, &mut rx, 9001, 50);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [g] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    assert_eq!(
        is_auto_attackable(&world, OTHER, g),
        is_auto_attackable(&world, OTHER, PLAYER)
    );
    assert!(!is_auto_attackable(&world, OTHER, g));
    assert_eq!(
        is_auto_attackable(&world, 9001, g),
        is_auto_attackable(&world, 9001, PLAYER)
    );
    assert!(is_auto_attackable(&world, g, 9001));
}

/// `storeGuardians` / `restoreGuardians`: the ids survive a relog, once.
#[test]
fn guardians_are_stored_and_restored() {
    use crate::game_loop::skills::guardian::{restore_guardians, store_guardians};
    use crate::model::components::player::PlayerVariables;
    let (mut world, _rx, summon) = unicorn_world();
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [g] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    store_guardians(&mut world, PLAYER);
    let var = |world: &World| {
        world
            .objects
            .get_component::<PlayerVariables>(&PLAYER)
            .and_then(|v| v.get_str("SUMMONED_GUARDIAN_NPC_IDS").map(str::to_string))
    };
    assert_eq!(var(&world).as_deref(), Some("17000"));
    crate::game_loop::npc::despawn_npc_by_oid(&mut world, g);
    assert!(guardians(&world).is_empty());

    restore_guardians(&mut world, PLAYER);
    let [restored] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    assert_eq!(
        crate::game_loop::npc::npc_id_of(&world, restored),
        Some(UNICORN)
    );
    assert_eq!(var(&world), None);
}

/// 88294's listeners, and a two-skill `AssistOwnerCast` (88222's entry in
/// Summoner's Attack Mastery 47918).
#[test]
fn assist_owner_effects_parse() {
    let buff = skill(88294, 1);
    assert!(buff.effects.iter().any(|e| matches!(
        e,
        SkillEffect::AssistOwnerAttack { summon_ids } if summon_ids == &[UNICORN]
    )));
    assert!(buff.effects.iter().any(|e| matches!(
        e,
        SkillEffect::AssistOwnerCast {
            summon_id: UNICORN,
            cast_skill_id: 88279,
            skills,
            on_finish_cast: false,
        } if skills == &[(88271, 1)]
    )));
    let mastery = skill(47918, 1);
    assert!(mastery.effects.iter().any(|e| matches!(
        e,
        SkillEffect::AssistOwnerCast {
            cast_skill_id: 88222,
            skills,
            ..
        } if skills == &[(88277, 1), (88273, 1)]
    )));
}

/// With 88294 on, the owner's Elemental Discharge (88279) has the unicorn
/// cast Unicorn's Kick (88271) at the owner's target 50 ms later; any other
/// cast does nothing.
#[test]
fn assist_owner_cast_has_the_unicorn_cast_at_the_owner_target() {
    use crate::model::components::combat::Casting;
    let (mut world, mut rx, summon) = unicorn_world();
    spawn_targeted_monster(&mut world, &mut rx, 9001, 100);
    world.data.skill_data.insert_for_test(skill(88271, 1));
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [g] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    assert!(live_buffs(&world, PLAYER).contains(&88294));

    crate::game_loop::skills::effects::fire_assist_owner_cast(
        &mut world,
        PLAYER,
        None,
        &skill(1204, 1),
    );
    advance_ticks(&mut world, 2);
    assert!(!world.objects.has_component::<Casting>(&g));

    crate::game_loop::skills::effects::fire_assist_owner_cast(
        &mut world,
        PLAYER,
        None,
        &skill(88279, 1),
    );
    assert_eq!(
        world.objects.get_component::<NpcAi>(&g).unwrap().target,
        9001
    );
    advance_ticks(&mut world, 1);
    assert!(world.objects.has_component::<Casting>(&g));
}

/// With 88294 on, the owner's landed swing makes the unicorn swing at the
/// same target.
#[test]
fn assist_owner_attack_has_the_unicorn_swing_too() {
    use crate::model::components::combat::AttackState;
    let (mut world, mut rx, summon) = unicorn_world();
    spawn_targeted_monster(&mut world, &mut rx, 9001, 100);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    let [g] = guardians(&world)[..] else {
        panic!("one guardian");
    };
    let swinging = |world: &World| {
        world
            .objects
            .get_component::<AttackState>(&g)
            .is_some_and(|st| st.attack_end_tick > world.tick)
    };
    assert!(!swinging(&world));
    crate::game_loop::skills::effects::fire_assist_owner_attack(&mut world, PLAYER, 9001);
    assert_eq!(
        world.objects.get_component::<NpcAi>(&g).unwrap().target,
        9001
    );
    assert!(swinging(&world));
}

/// A one-handed weapon and a shield on the player; returns their object ids.
fn arm_player(world: &mut World) -> (i32, i32) {
    use crate::data::item_data::kinds::ItemKind;
    use crate::data::item_data::{SLOT_L_HAND, SLOT_R_HAND};
    use crate::game_loop::tests::skill_shield_tests::gear;
    world
        .data
        .item_data
        .insert_for_test(gear(7701, ItemKind::Weapon, SLOT_R_HAND));
    world
        .data
        .item_data
        .insert_for_test(gear(7700, ItemKind::Armor, SLOT_L_HAND));
    (
        grant_and_equip(world, PLAYER, CID, 7701),
        grant_and_equip(world, PLAYER, CID, 7700),
    )
}

fn worn(world: &World, slot: crate::model::inventory::PaperdollSlot) -> i32 {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .paperdoll_object_id(slot)
}

/// Disarm (51247): the weapon comes off and can't be put back on while it
/// lasts; at the end it goes back on.
#[test]
fn disarm_takes_the_weapon_for_the_buff() {
    use crate::model::inventory::PaperdollSlot;
    let (mut world, _rx) = world();
    let (weapon, shield) = arm_player(&mut world);
    assert_eq!(worn(&world, PaperdollSlot::RHand), weapon);
    let disarm = skill(51247, 1);
    world.data.skill_data.insert_for_test(disarm.clone());
    assert!(
        disarm
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Disarm))
    );
    crate::game_loop::skills::effects::apply_continuous_effects(
        &mut world, OTHER, PLAYER, &disarm, None, false,
    );
    assert_eq!(worn(&world, PaperdollSlot::RHand), 0);
    assert_eq!(worn(&world, PaperdollSlot::LHand), shield);

    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    w.write_i32(0);
    crate::game_loop::items::handle_use_item(&mut world, CID, &w.into_bytes());
    assert_eq!(worn(&world, PaperdollSlot::RHand), 0);

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 51247);
    assert_eq!(worn(&world, PaperdollSlot::RHand), weapon);
}

/// Mortal Piercing's `DisarmShield chance=30`: the shield comes off on a
/// passing probability roll only.
#[test]
fn disarm_shield_rolls_its_chance() {
    use crate::model::inventory::PaperdollSlot;
    let (mut world, _rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    let (_, shield) = arm_player(&mut world);
    let effect = SkillEffect::DisarmShield { chance: 30 };
    let s = Skill {
        id: 47357,
        level: 1,
        // Level with the target, so the threshold is the chance itself.
        magic_level: crate::game_loop::helpers::player(&world, PLAYER)
            .unwrap()
            .level,
        effects: vec![effect],
        ..Default::default()
    };
    world.force_rolls([30; 16]);
    apply_skill_effects(&mut world, OTHER, PLAYER, &s);
    assert_eq!(worn(&world, PaperdollSlot::LHand), shield);
    world.clear_forced_rolls();
    world.force_rolls([29; 16]);
    apply_skill_effects(&mut world, OTHER, PLAYER, &s);
    assert_eq!(worn(&world, PaperdollSlot::LHand), 0);
    assert!(
        skill(47357, 1)
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::DisarmShield { chance: 30 }))
    );
}

/// Pa'agrio's Touch (45446): 5 CP a tick, up to the max.
#[test]
fn cp_heal_over_time_restores_cp() {
    use crate::model::components::stats::PlayerVitals;
    let (mut world, _rx) = world();
    let touch = skill(45446, 1);
    assert!(
        touch
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CpHealOverTime { ticks: 3, .. }))
    );
    world.data.skill_data.insert_for_test(touch.clone());
    let max = {
        let pv = world
            .objects
            .get_component_mut::<PlayerVitals>(&PLAYER)
            .unwrap();
        pv.cur_cp = 0.0;
        pv.max_cp
    };
    crate::game_loop::skills::effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &touch, None, false,
    );
    advance_ticks(&mut world, 200);
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&PLAYER)
        .unwrap()
        .cur_cp;
    assert!(cp > 0.0 && cp <= f64::from(max), "cp {cp} of {max}");
}

/// Rose Thorns (88587): `PullToTarget radius=200`, `delay` and
/// `animationSpeed` as declared.
#[test]
fn pull_to_target_parses() {
    let thorns = skill(88587, 1);
    let pull = thorns
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::PullToTarget {
                fly_type,
                timing,
                radius,
            } => Some((*fly_type, *timing, *radius)),
            _ => None,
        })
        .expect("PullToTarget");
    assert_eq!(pull.0, crate::enums::FlyType::WarpForward);
    assert_eq!(
        (pull.1.speed, pull.1.delay, pull.1.animation_speed, pull.2),
        (1000, 200, 400, 200)
    );
}

/// `PullToTarget` drags everything within the radius of the effected onto
/// it, bar the effected, the effector and town NPCs; past the radius stays.
#[test]
fn pull_to_target_gathers_the_creatures_round_the_target() {
    let (mut world, _rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 250, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 1, 100, 0, 0);
    add_test_npc(&mut world, MOB + 1, 20001, "Monster", 1, 100, 400, 0);
    add_test_npc(&mut world, MOB + 2, 30001, "Merchant", 1, 100, 150, 0);
    let mut thorns = skill(88587, 1);
    thorns
        .effects
        .retain(|e| matches!(e, SkillEffect::PullToTarget { .. }));
    thorns.magic_level = 1;
    world.force_rolls([0; 16]);

    apply_skill_effects(&mut world, PLAYER, MOB, &thorns);
    let xy = |w: &World, oid| {
        let p = pos(w, oid);
        (p.x, p.y)
    };
    assert_eq!(xy(&world, OTHER), (100, 0));
    assert_eq!(pos(&world, OTHER).z, pos(&world, MOB).z + 20);
    assert_eq!(xy(&world, PLAYER), (0, 0));
    assert_eq!(xy(&world, MOB), (100, 0));
    assert_eq!(xy(&world, MOB + 1), (100, 400));
    assert_eq!(xy(&world, MOB + 2), (100, 150));
}

/// Constraint (87381): `CallSkillByEnemyRace` lists a leg per race; only the
/// effected's race lands.
#[test]
fn call_skill_by_enemy_race_lands_the_targets_race_leg() {
    use crate::enums::Race;
    let (mut world, _rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    let mut constraint = skill(87381, 1);
    constraint
        .effects
        .retain(|e| matches!(e, SkillEffect::CallSkillByEnemyRace { .. }));
    let Some(SkillEffect::CallSkillByEnemyRace {
        skills,
        skill_level,
    }) = constraint.effects.first().cloned()
    else {
        panic!("CallSkillByEnemyRace");
    };
    assert_eq!(skill_level, 1);
    assert_eq!(skills.len(), 8);
    assert!(skills.contains(&(Race::Human, 87414)));
    assert!(skills.contains(&(Race::HighElf, 87700)));
    for &(_, id) in &skills {
        world.data.skill_data.insert_for_test(skill(id, 1));
    }
    let race = crate::game_loop::skills::conditions::race_of(&world, OTHER).expect("race");
    let leg = skills.iter().find(|&&(r, _)| r == race).unwrap().1;
    world.force_rolls([0; 16]);

    apply_skill_effects(&mut world, PLAYER, OTHER, &constraint);
    let landed = live_buffs(&world, OTHER);
    assert!(landed.contains(&leg), "{landed:?}");
    assert!(
        skills
            .iter()
            .all(|&(_, id)| id == leg || !landed.contains(&id))
    );
}

/// Pa'agrio's Barrier (45447): `DIFF`, 10000 plus 30 % of the caster's max
/// HP, for three hits.
#[test]
fn absorb_damage_parses() {
    let barrier = skill(45447, 1);
    assert!(barrier.effects.iter().any(|e| matches!(
        e,
        SkillEffect::AbsorbDamage {
            damage: 10000.0,
            per: false,
            hits: 3,
            caster_hp_mod: 30.0,
        }
    )));
}

fn shield(world: &mut World, damage: f64, hits: i32) -> Skill {
    let mut s = skill(45447, 1);
    s.effects = vec![SkillEffect::AbsorbDamage {
        damage,
        per: false,
        hits,
        caster_hp_mod: 0.0,
    }];
    world.data.skill_data.insert_for_test(s.clone());
    s
}

fn hit(world: &mut World, damage: f64) {
    crate::game_loop::combat::apply_physical_damage(
        world,
        MOB,
        PLAYER,
        damage,
        crate::game_loop::combat::DamageHit::default(),
    );
}

/// A `DIFF` shield soaks hits until its pool is spent; the hit that empties
/// it lands the rest and the buff ends.
#[test]
fn absorb_damage_soaks_until_the_pool_runs_out() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let barrier = shield(&mut world, 50.0, -1);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &barrier);
    set_pools(&mut world, PLAYER, 3000.0, 100.0);

    hit(&mut world, 30.0);
    assert_eq!(pools(&world, PLAYER).0, 3000.0);
    assert!(buffed(&world, PLAYER, 45447));

    // The buff's exit recomputes the max pools ahead of the 10 that lands.
    hit(&mut world, 30.0);
    assert!(!buffed(&world, PLAYER, 45447));
    let max_hp = f64::from(
        world
            .objects
            .get_component::<Vitals>(&PLAYER)
            .unwrap()
            .max_hp,
    );
    assert_eq!(pools(&world, PLAYER).0, max_hp.min(3000.0) - 10.0);
}

/// `hits` ends the shield on the hit past the limit, which Java still
/// soaks; a DoT tick goes straight through.
#[test]
fn absorb_damage_counts_its_hits() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let barrier = shield(&mut world, 100_000.0, 1);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &barrier);
    set_pools(&mut world, PLAYER, 3000.0, 100.0);

    crate::game_loop::combat::apply_physical_damage(
        &mut world,
        MOB,
        PLAYER,
        50.0,
        crate::game_loop::combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert_eq!(pools(&world, PLAYER).0, 2950.0);

    hit(&mut world, 100.0);
    assert!(buffed(&world, PLAYER, 45447));
    hit(&mut world, 100.0);
    assert!(!buffed(&world, PLAYER, 45447));
    let max_hp = f64::from(
        world
            .objects
            .get_component::<Vitals>(&PLAYER)
            .unwrap()
            .max_hp,
    );
    assert_eq!(pools(&world, PLAYER).0, max_hp.min(2950.0));
}

/// Born to Die (45349): a lethal blow leaves HP/MP/CP at 1 and casts
/// Reviving After Death and Forbidden to Die; the next one, under Forbidden
/// to Die's `BLOCK_RESURRECTION`, kills.
#[test]
fn born_to_die_cheats_one_death() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    for id in [45346, 45347] {
        world.data.skill_data.insert_for_test(skill(id, 1));
    }
    learn_skill(&mut world, PLAYER, &skill(45349, 1));
    set_pools(&mut world, PLAYER, 3000.0, 100.0);

    hit(&mut world, 100_000.0);
    advance_ticks(&mut world, 5);
    assert!(!crate::game_loop::helpers::is_dead(&world, PLAYER));
    assert_eq!(pools(&world, PLAYER), (1.0, 1.0));
    assert!(
        buffed(&world, PLAYER, 45346),
        "{:?}",
        live_buffs(&world, PLAYER)
    );
    assert!(buffed(&world, PLAYER, 45347));

    // Reviving After Death blocks HP for 3 s; past it, the next blow kills.
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 45346);
    hit(&mut world, 100_000.0);
    assert!(crate::game_loop::helpers::is_dead(&world, PLAYER));
}

/// Nature Spirit (87751): `DEBUFF` over eight crowd-control slots. Rainbow
/// Dispersion's `PER` throws in Java, so its effect is dropped.
#[test]
fn abnormal_time_change_parses() {
    let spirit = skill(87751, 1);
    let Some((slots, debuff)) = spirit.effects.iter().find_map(|e| match e {
        SkillEffect::AbnormalTimeChange { slots, debuff, .. } => Some((slots.clone(), *debuff)),
        _ => None,
    }) else {
        panic!("AbnormalTimeChange");
    };
    assert!(debuff);
    assert_eq!(slots.len(), 8);
    assert!(slots.contains(&"STUN".to_string()));
    assert!(
        !skill(88286, 1)
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::AbnormalTimeChange { .. }))
    );
}

/// A dispellable timed effect: a 30 s copy of Valakas' Necklace's pump.
fn timed(world: &mut World, id: i32, abnormal_type: &str, debuff: bool) -> Skill {
    let mut s = skill(87751, 1);
    s.id = id;
    s.abnormal_time = 30;
    s.abnormal_type = abnormal_type.into();
    s.can_be_dispelled = true;
    s.is_debuff = debuff;
    s.effects = skill(50353, 1)
        .effects
        .into_iter()
        .filter(|e| matches!(e, SkillEffect::StatModifier(_)))
        .take(1)
        .collect();
    world.data.skill_data.insert_for_test(s.clone());
    s
}

fn expiry(world: &World, oid: i32, id: i32) -> Option<u64> {
    world
        .objects
        .get_component::<Buffs>(&oid)?
        .0
        .iter()
        .find(|b| b.skill_id == id)
        .map(|b| b.expires_at_tick)
}

fn time_change(slots: &[&str], time: i32, debuff: bool) -> Skill {
    let mut s = skill(87751, 1);
    s.effects = vec![SkillEffect::AbnormalTimeChange {
        slots: slots.iter().map(|s| s.to_string()).collect(),
        time,
        debuff,
    }];
    s
}

/// `DIFF` adds its seconds to what is left of the listed slots' effects;
/// the buff outlives its first expiry.
#[test]
fn abnormal_time_change_diff_extends_the_listed_slots() {
    let (mut world, _rx) = world();
    let up = timed(&mut world, 900_001, "PA_UP", false);
    let other = timed(&mut world, 900_002, "MA_UP", false);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &up);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &other);
    let start = world.tick;
    advance_ticks(&mut world, 100);

    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &time_change(&["PA_UP"], 10, false),
    );
    assert_eq!(expiry(&world, PLAYER, 900_001), Some(world.tick + 300));
    assert_eq!(expiry(&world, PLAYER, 900_002), Some(start + 300));

    advance_ticks(&mut world, 250);
    assert!(buffed(&world, PLAYER, 900_001));
    assert!(!buffed(&world, PLAYER, 900_002));
    advance_ticks(&mut world, 60);
    assert!(!buffed(&world, PLAYER, 900_001));
}

/// `DEBUFF` restarts each debuff at its full duration and leaves buffs be.
#[test]
fn abnormal_time_change_debuff_restarts_the_debuffs() {
    let (mut world, _rx) = world();
    let down = timed(&mut world, 900_003, "STUN", true);
    let up = timed(&mut world, 900_004, "PA_UP", false);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &down);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &up);
    let start = world.tick;
    advance_ticks(&mut world, 200);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &time_change(&[], -1, true));
    assert_eq!(expiry(&world, PLAYER, 900_003), Some(world.tick + 300));
    assert_eq!(expiry(&world, PLAYER, 900_004), Some(start + 300));
}

/// Flame Grip (48824): a gripped player takes no one else's `Heal`, but
/// their own still lands.
#[test]
fn faceoff_refuses_someone_elses_heal() {
    let (mut world, _rx) = world();
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 50, 0);
    let mut grip = skill(48824, 1);
    assert!(
        grip.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Faceoff))
    );
    // Flame Grip lands at `activateRate` 60; the test wants it landed.
    grip.activate_rate = -1;
    apply_skill_effects(&mut world, OTHER, PLAYER, &grip);
    set_pools(&mut world, PLAYER, 100.0, 100.0);
    let mut heal = skill(87751, 1);
    heal.effects = vec![SkillEffect::Heal { power: 500.0 }];

    apply_skill_effects(&mut world, OTHER, PLAYER, &heal);
    assert_eq!(pools(&world, PLAYER).0, 100.0);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    assert!(pools(&world, PLAYER).0 > 100.0);
}

/// Powerful Servitor Share (45054): the servitor takes the owner's Valakas'
/// Necklace (P. Atk. +5 %) while it is up and gives it back after.
#[test]
fn servitor_share_skills_lends_the_jewel_passives() {
    const SERVITOR_NPC: i32 = 14001;
    let (mut world, _rx) = world();
    let mut t = crate::data::npc_data::default_template(SERVITOR_NPC);
    t.type_name = "Servitor".into();
    t.base_p_atk = 1000.0;
    world.data.npc_data.insert_for_test(t);
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, PLAYER, SERVITOR_NPC, 0, 0, 0, 0)
            .expect("servitor");
    learn_skill(&mut world, PLAYER, &skill(50353, 1));
    let share = skill(45054, 1);
    assert!(
        share
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::ServitorShareSkills))
    );
    world.data.skill_data.insert_for_test(share.clone());
    let p_atk = |w: &World| {
        w.objects
            .get_component::<model::components::stats::CombatStats>(&servitor)
            .unwrap()
            .p_atk
    };
    let before = p_atk(&world);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &share);
    assert!(
        (p_atk(&world) / before - 1.05).abs() < 1e-6,
        "{} {before}",
        p_atk(&world)
    );

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 45054);
    assert_eq!(p_atk(&world), before);
}

const SHADOW_NPC: i32 = 15995;

/// Summon Shadow (87454) and Shadow Blast (87155).
#[test]
fn shadow_effects_parse() {
    assert!(skill(87454, 1).effects.iter().any(|e| matches!(
        e,
        SkillEffect::SummonShadow {
            npc_id: SHADOW_NPC,
            despawn_delay: 10000
        }
    )));
    assert!(skill(87155, 1).effects.iter().any(|e| matches!(
        e,
        SkillEffect::ShadowBlast {
            skill_id: 87453,
            skill_level: 1
        }
    )));
}

/// A world with the Shadow template, its two skills, and a summoned shadow.
fn shadow_world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut rx) = world();
    let mut t = crate::data::npc_data::default_template(SHADOW_NPC);
    t.type_name = "Shadow".into();
    t.targetable = false;
    t.base_p_atk = 2000.0;
    t.base_hp_max = 300_000.0;
    t.base_mp_max = 18000.0;
    world.data.npc_data.insert_for_test(t);
    for id in [87452, 87453] {
        world.data.skill_data.insert_for_test(skill(id, 1));
    }
    spawn_targeted_monster(&mut world, &mut rx, MOB, 60);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(87454, 1));
    let shadow = world
        .objects
        .get_component::<crate::model::components::summons::SummonedNpcs>(&PLAYER)
        .and_then(|l| l.0.first().copied())
        .expect("shadow");
    (world, rx, shadow)
}

fn mob_hp(world: &World) -> f64 {
    world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp
}

/// The shadow stands at the owner, takes their buffs (for the time they
/// landed with) and passives, cannot be attacked, and goes after 10 s.
#[test]
fn summon_shadow_leaves_a_decoy_with_the_owners_effects() {
    let (mut world, mut rx) = world();
    let mut t = crate::data::npc_data::default_template(SHADOW_NPC);
    t.type_name = "Shadow".into();
    world.data.npc_data.insert_for_test(t);
    let up = timed(&mut world, 900_005, "PA_UP", false);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &up);
    learn_skill(&mut world, PLAYER, &skill(50353, 1));
    advance_ticks(&mut world, 50);
    drain(&mut rx);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(87454, 1));
    let shadow = world
        .objects
        .get_component::<crate::model::components::summons::SummonedNpcs>(&PLAYER)
        .and_then(|l| l.0.first().copied())
        .expect("shadow");
    assert!(crate::game_loop::skills::shadow::is_shadow(&world, shadow));
    let (p, s) = (pos(&world, PLAYER), pos(&world, shadow));
    assert_eq!((s.x, s.y), (p.x, p.y));
    // The copy runs the full 30 s, not the 25 left on the owner's.
    assert_eq!(expiry(&world, shadow, 900_005), Some(world.tick + 300));
    assert!(
        world
            .objects
            .get_component::<crate::model::components::summons::SharedPassives>(&shadow)
            .is_some_and(|p| p.0.contains(&(50353, 1)))
    );
    assert!(!crate::game_loop::combat::target::is_auto_attackable(
        &world, MOB, shadow
    ));

    advance_ticks(&mut world, 101);
    assert!(
        !world
            .objects
            .has_component::<crate::model::npc::Npc>(&shadow)
    );
}

/// Every 2 s the shadow casts Blind Shadow Strike round itself.
#[test]
fn a_shadow_strikes_round_itself_every_two_seconds() {
    let (mut world, _rx, _shadow) = shadow_world();
    let before = mob_hp(&world);
    advance_ticks(&mut world, 15);
    assert_eq!(mob_hp(&world), before);
    advance_ticks(&mut world, 10);
    assert!(mob_hp(&world) < before);
}

/// Shadow Blast sets the shadow off on what is round it, and it is gone.
#[test]
fn shadow_blast_sets_the_shadow_off() {
    let (mut world, _rx, shadow) = shadow_world();
    let before = mob_hp(&world);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill(87155, 1));
    advance_ticks(&mut world, 2);
    assert!(
        !world
            .objects
            .has_component::<crate::model::npc::Npc>(&shadow)
    );
    assert!(mob_hp(&world) < before);
}

/// The closing census pass: Expanded Potential of Dyes, Critical Creation
/// and Master of Creation pump their stats, and My Teleport Extension (an
/// instant on a passive) parses empty.
#[test]
fn the_craft_and_dye_passives_pump_their_stats() {
    use crate::model::stats::Stat;
    let stat_of = |id: i32, level: i32| -> Vec<(Stat, f64)> {
        skill(id, level)
            .effects
            .iter()
            .filter_map(|e| match e {
                SkillEffect::StatModifier(m) => Some((m.stat, m.amount)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(stat_of(45269, 1), [(Stat::HennaSlotsAvailable, 1.0)]);
    assert_eq!(stat_of(53001, 3), [(Stat::CraftingCritical, 10.0)]);
    assert_eq!(stat_of(53002, 2), [(Stat::CraftRate, 10.0)]);
    assert!(skill(45473, 1).effects.is_empty());
}

/// Head Accessory Display (17192) flips the accessory between shown and
/// hidden, says which, and the UserInfo byte follows.
#[test]
fn head_accessory_display_toggles_the_accessory() {
    use crate::model::components::player::{HAIR_ACCESSORY_ENABLED, PlayerVariables};
    let (mut world, mut rx) = world();
    let display = skill(17192, 1);
    assert!(
        display
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::HairAccessorySet))
    );
    let shown = |world: &World| {
        world
            .objects
            .get_component::<PlayerVariables>(&PLAYER)
            .is_none_or(|v| v.get_bool(HAIR_ACCESSORY_ENABLED, true))
    };
    assert!(shown(&world));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &display);
    assert!(!shown(&world));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::HEAD_ACCESSORIES_ARE_NO_LONGER_SHOWN
    ));
    let view = crate::model::PlayerView::of_world(&world, PLAYER).expect("view");
    assert!(!crate::network::user_info::hair_accessory_enabled(&view));

    apply_skill_effects(&mut world, PLAYER, PLAYER, &display);
    assert!(shown(&world));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::HEAD_ACCESSORIES_ARE_VISIBLE_FROM_NOW_ON
    ));
}

/// Silent Mind (946) parses its `CheapShot` flag.
#[test]
fn silent_mind_carries_cheap_shot() {
    assert!(
        skill(946, 1)
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CheapShot))
    );
}

/// E13.1c: the damage effects parse at their carriers.
#[test]
fn combat_damage_effects_parse() {
    let has = |id: i32, level: i32, f: &dyn Fn(&SkillEffect) -> bool| {
        skill(id, level).effects.iter().any(f)
    };
    assert!(has(50045, 1, &|e| matches!(
        e,
        SkillEffect::RealDamage { power, .. } if *power == 10000.0
    )));
    assert!(has(82149, 2, &|e| matches!(
        e,
        SkillEffect::ReduceDamage { amount, per: false } if *amount == 50.0
    )));
    assert!(has(6688, 1, &|e| matches!(
        e,
        SkillEffect::DamOverTimePercent { ticks: 5, can_kill: false, power } if *power == 0.02
    )));
    assert!(has(1439, 1, &|e| matches!(
        e,
        SkillEffect::MagicalDamageByAbnormal { power } if *power == 96.0
    )));
    assert!(has(47655, 1, &|e| matches!(
        e,
        SkillEffect::PhysicalDamageByTargets { max_target_multiplier: 7, target_multiplier, .. }
            if *target_multiplier == 0.05
    )));
}

fn real_damage_skill(power: f64, per: bool) -> Skill {
    Skill {
        id: 99_101,
        level: 1,
        effects: vec![SkillEffect::RealDamage { power, per }],
        ..Default::default()
    }
}

/// `RealDamage` `DIFF`: `power − power · (min(REAL_DAMAGE_RESIST, 1.8) − 1)`
/// straight off the HP, and a kill when it empties.
#[test]
fn real_damage_reads_the_resist_and_kills() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    world.objects.add_components(
        &MOB,
        crate::model::components::stats::StatModifiers::default(),
    );
    set_pools(&mut world, MOB, 3000.0, 0.0);
    set_mul_modifier(
        &mut world,
        MOB,
        crate::model::stats::Stat::RealDamageResist,
        1.5,
    );
    apply_skill_effects(&mut world, PLAYER, MOB, &real_damage_skill(1000.0, false));
    assert_eq!(pools(&world, MOB).0, 2500.0, "1000 − 1000 · 0.5");

    set_mul_modifier(
        &mut world,
        MOB,
        crate::model::stats::Stat::RealDamageResist,
        3.0,
    );
    apply_skill_effects(&mut world, PLAYER, MOB, &real_damage_skill(1000.0, false));
    assert_eq!(pools(&world, MOB).0, 2300.0, "the resist caps at 1.8");

    apply_skill_effects(
        &mut world,
        PLAYER,
        MOB,
        &real_damage_skill(100_000.0, false),
    );
    assert!(crate::game_loop::helpers::is_dead(&world, MOB));
}

/// `ReduceDamage` `DIFF` cuts every hit by `amount` less the attacker's
/// `IGNORE_REDUCE_DAMAGE`; a DoT tick is not cut.
#[test]
fn reduce_damage_cuts_the_hit() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    world.objects.add_components(
        &MOB,
        crate::model::components::stats::StatModifiers::default(),
    );
    let mut guard = skill(45447, 1);
    guard.effects = vec![SkillEffect::ReduceDamage {
        amount: 100.0,
        per: false,
    }];
    world.data.skill_data.insert_for_test(guard.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &guard);
    set_pools(&mut world, PLAYER, 3000.0, 100.0);
    let hp = |world: &World| pools(world, PLAYER).0;

    hit(&mut world, 300.0);
    assert_eq!(hp(&world), 2800.0, "300 − 100");
    set_add_modifier(
        &mut world,
        MOB,
        crate::model::stats::Stat::IgnoreReduceDamage,
        30.0,
    );
    hit(&mut world, 300.0);
    assert_eq!(hp(&world), 2570.0, "300 − (100 − 30)");
    crate::game_loop::combat::apply_physical_damage(
        &mut world,
        MOB,
        PLAYER,
        300.0,
        crate::game_loop::combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert_eq!(hp(&world), 2270.0, "a DoT tick goes through whole");
}

/// `DamOverTimePercent`: each tick takes `curHp · power · ticks · ratio /
/// 1000`.
#[test]
fn dam_over_time_percent_takes_a_share_of_the_current_hp() {
    let (mut world, _rx) = world();
    let mut soup = skill(6688, 1);
    soup.effects = vec![SkillEffect::DamOverTimePercent {
        power: 0.02,
        ticks: 5,
        can_kill: false,
    }];
    world.data.skill_data.insert_for_test(soup.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &soup);
    set_pools(&mut world, PLAYER, 3000.0, 100.0);
    let ratio = world.cfg.character.effect_tick_ratio_ms as f64;
    advance_ticks(&mut world, (5.0 * ratio / 100.0) as u64 + 1);
    let expected = 3000.0 - 3000.0 * 0.02 * 5.0 * ratio / 1000.0;
    assert!(
        (pools(&world, PLAYER).0 - expected).abs() < 1e-6,
        "{} vs {expected}",
        pools(&world, PLAYER).0
    );
}

/// `MagicalDamageByAbnormal`: `× (buffCount · 0.3 + 1.3) / 4` over the
/// target's good buffs.
#[test]
fn magical_damage_by_abnormal_scales_with_the_buffs() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let nuke = Skill {
        id: 99_102,
        level: 1,
        magic_type: 1,
        effects: vec![SkillEffect::MagicalDamageByAbnormal { power: 100.0 }],
        ..Default::default()
    };
    let dealt = |world: &mut World| {
        set_pools(world, MOB, 1_000_000.0, 0.0);
        world.force_rolls([99; 16]);
        apply_skill_effects(world, PLAYER, MOB, &nuke);
        world.clear_forced_rolls();
        1_000_000.0 - pools(world, MOB).0
    };
    let bare = dealt(&mut world);
    for id in [99_103, 99_104] {
        let mut b = crate::model::skill::active_buff::ActiveBuff::passive_pump(id, 1, Vec::new());
        b.passive = false;
        b.slot = crate::model::skill::BuffSlot::Buff;
        b.abnormal_type = format!("TEST_{id}");
        world
            .objects
            .get_component_mut::<crate::model::components::skills::Buffs>(&MOB)
            .unwrap()
            .0
            .push(b);
    }
    let buffed = dealt(&mut world);
    let want = bare * (2.0 * 0.3 + 1.3) / 1.3;
    assert!((buffed - want).abs() <= 1.0, "{buffed} vs {want}");
}

/// `PhysicalDamageByTargets`: two objects near the target pay `× 1.25`
/// power; a crowd of five `× (1 − 5 · 0.05)` — the same hit as a plain
/// `PhysicalDamage` of that power.
#[test]
fn physical_damage_by_targets_thins_out_in_a_crowd() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let plain = |power: f64| SkillEffect::PhysicalDamage {
        power,
        p_atk_mod: 1.0,
        p_def_mod: 1.0,
        critical_chance: 0.0,
        ignore_shield_defence: true,
        abnormals: Vec::new(),
        abnormal_damage_mod: 1.0,
        abnormal_power_mod: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
        repeat_count: 1,
        chance_to_repeat: 0,
    };
    let with = |effect: SkillEffect| Skill {
        id: 99_105,
        level: 1,
        effects: vec![effect],
        ..Default::default()
    };
    let strike = with(SkillEffect::PhysicalDamageByTargets {
        damage: Box::new(plain(1000.0)),
        target_multiplier: 0.05,
        max_target_multiplier: 7,
    });
    let dealt = |world: &mut World, skill: &Skill| {
        set_pools(world, MOB, 1_000_000.0, 0.0);
        world.force_rolls([99; 16]);
        apply_skill_effects(world, PLAYER, MOB, skill);
        world.clear_forced_rolls();
        1_000_000.0 - pools(world, MOB).0
    };
    // The player and the mob: 2.
    assert_eq!(
        dealt(&mut world, &strike),
        dealt(&mut world, &with(plain(1250.0)))
    );
    for (i, oid) in [0x4000_0301, 0x4000_0302, 0x4000_0303]
        .into_iter()
        .enumerate()
    {
        spawn_targeted_monster(&mut world, &mut rx, oid, 60 + i as i32 * 10);
    }
    assert_eq!(
        dealt(&mut world, &strike),
        dealt(&mut world, &with(plain(750.0)))
    );
}

/// The skill-control effects parse off their dist carriers.
#[test]
fn skill_control_effects_parse() {
    use crate::model::skill::effects::VitalModify;
    let has = |id: i32, f: &dyn Fn(&SkillEffect) -> bool| skill(id, 1).effects.iter().any(f);
    assert!(has(48445, &|e| matches!(e, SkillEffect::BlockSkill { .. })));
    assert!(has(
        88592,
        &|e| matches!(e, SkillEffect::DisableSkill { skill_ids } if !skill_ids.is_empty())
    ));
    assert!(has(
        88468,
        &|e| matches!(e, SkillEffect::ResistSkill { skills } if skills.contains(&(88408, 1)))
    ));
    assert!(has(45405, &|e| matches!(
        e,
        SkillEffect::Synergy { party_buff_skill_id: 45403, skill_level_scale_to: 5, min_slot: 2, ticks: 5, required_slots, .. }
            if required_slots == &["SONG_OF_HUNTER".to_string()]
    )));
    assert!(has(47719, &|e| matches!(
        e,
        SkillEffect::CallSkillOnEnemyDeath { .. }
    )));
    assert!(has(51249, &|e| matches!(
        e,
        SkillEffect::SkillTurningOverTime {
            chance: 10,
            ticks: 1,
            ..
        }
    )));
    assert!(has(51414, &|e| matches!(e, SkillEffect::HpCpHeal { .. })));
    assert!(has(16389, &|e| matches!(
        e,
        SkillEffect::ModifyVital {
            mode: VitalModify::Set,
            hp: 1,
            mp: 1,
            cp: 1
        }
    )));
    assert!(has(489, &|e| matches!(e, SkillEffect::TransferHate { .. })));
}

/// A synthetic continuous carrier for one effect, registered so the
/// started-skill scans can resolve it.
fn carrier(world: &mut World, id: i32, effect: SkillEffect) -> Skill {
    let s = Skill {
        id,
        level: 1,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_level: 1,
        abnormal_type: format!("TEST_{id}"),
        effects: vec![effect],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(s.clone());
    s
}

/// `BlockSkill` refuses the listed magic type at `checkUseConditions`.
#[test]
fn block_skill_refuses_the_listed_magic_type() {
    use crate::game_loop::skills::effects::skill_use_blocked;
    let (mut world, _rx) = world();
    let block = carrier(
        &mut world,
        99_201,
        SkillEffect::BlockSkill {
            magic_types: vec![1],
            skill_ids: vec![1556],
        },
    );
    let magic = Skill {
        id: 99_202,
        magic_type: 1,
        ..Default::default()
    };
    let physical = Skill {
        id: 99_203,
        ..Default::default()
    };
    assert!(!skill_use_blocked(&world, PLAYER, &magic));
    apply_skill_effects(&mut world, PLAYER, PLAYER, &block);
    assert!(skill_use_blocked(&world, PLAYER, &magic));
    assert!(!skill_use_blocked(&world, PLAYER, &physical));
    assert!(skill_use_blocked(&world, PLAYER, &skill(1556, 5)));
}

/// `DisableSkill` locks a known skill for as long as the buff lasts.
#[test]
fn disable_skill_locks_until_the_buff_goes() {
    use crate::game_loop::skills::cast::is_skill_disabled;
    let (mut world, _rx) = world();
    world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(1556, 5);
    let lock = carrier(
        &mut world,
        99_204,
        SkillEffect::DisableSkill {
            skill_ids: vec![1556, 99_999],
        },
    );
    let shield = skill(1556, 5);
    world.data.skill_data.insert_for_test(shield.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &lock);
    assert!(is_skill_disabled(&world, PLAYER, &shield));
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 99_204);
    assert!(!is_skill_disabled(&world, PLAYER, &shield));
}

/// `ModifyVital`, the `SET` and `PER` arms — `PER` moves only by whole
/// hundreds (Java's int division).
fn modify_vital(id: i32, mode: crate::model::skill::effects::VitalModify, value: i32) -> Skill {
    Skill {
        id,
        level: 1,
        effects: vec![SkillEffect::ModifyVital {
            mode,
            hp: value,
            mp: value,
            cp: -1,
        }],
        ..Default::default()
    }
}

#[test]
fn modify_vital_sets_and_scales() {
    use crate::model::skill::effects::VitalModify;
    let (mut world, _rx) = world();
    set_pools(&mut world, PLAYER, 3000.0, 3000.0);
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &modify_vital(99_205, VitalModify::Per, 50),
    );
    assert_eq!(pools(&world, PLAYER), (3000.0, 3000.0));
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &modify_vital(99_205, VitalModify::Per, 100),
    );
    assert_eq!(pools(&world, PLAYER), (5000.0, 5000.0));
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &modify_vital(99_206, VitalModify::Set, 1),
    );
    assert_eq!(pools(&world, PLAYER), (1.0, 1.0));
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &modify_vital(99_207, VitalModify::Diff, -10),
    );
    assert_eq!(pools(&world, PLAYER), (0.0, 0.0));
    assert!(!crate::game_loop::helpers::is_dead(&world, PLAYER));
}

/// `ResistSkill` drops the whole application of the named skill — at any
/// level when its level is 0, else only at that level.
#[test]
fn resist_skill_ignores_the_named_skill() {
    use crate::model::skill::effects::VitalModify;
    let (mut world, _rx) = world();
    let resist = carrier(
        &mut world,
        99_208,
        SkillEffect::ResistSkill {
            skills: vec![(99_206, 0), (99_207, 2)],
        },
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &resist);
    set_pools(&mut world, PLAYER, 3000.0, 3000.0);
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &modify_vital(99_206, VitalModify::Set, 1),
    );
    assert_eq!(pools(&world, PLAYER), (3000.0, 3000.0));
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &modify_vital(99_207, VitalModify::Set, 1),
    );
    assert_eq!(pools(&world, PLAYER), (1.0, 1.0));
}

/// `HpCpHeal`: the HP heal stops at the cap and the rest spills into CP.
#[test]
fn hp_cp_heal_spills_into_cp() {
    use crate::model::components::stats::PlayerVitals;
    let (mut world, mut rx) = world();
    set_pools(&mut world, PLAYER, 4600.0, 0.0);
    {
        let cp = world
            .objects
            .get_component_mut::<PlayerVitals>(&PLAYER)
            .unwrap();
        cp.max_cp = 2000;
        cp.cur_cp = 0.0;
    }
    let heal = Skill {
        id: 99_209,
        level: 1,
        // Static: no mAtk term.
        magic_type: 2,
        effects: vec![SkillEffect::HpCpHeal { power: 1000.0 }],
        ..Default::default()
    };
    drain(&mut rx);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    assert_eq!(pools(&world, PLAYER).0, 5000.0);
    assert_eq!(
        world
            .objects
            .get_component::<PlayerVitals>(&PLAYER)
            .unwrap()
            .cur_cp,
        600.0
    );
    let sent = drain(&mut rx);
    assert!(has_system_message(&sent, sm_ids::S1_HP_HAS_BEEN_RESTORED));
    assert!(has_system_message(&sent, sm_ids::YOU_HAVE_RECOVERED_S1_CP));
}

/// `TransferHate`: a mob that hates the caster drops it to nothing and hates
/// the effected by the same amount.
#[test]
fn transfer_hate_moves_the_casters_hate() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let decoy = 0x4000_0301;
    spawn_targeted_monster(&mut world, &mut rx, decoy, 80);
    world
        .objects
        .get_component_mut::<crate::model::npc::AggroList>(&MOB)
        .unwrap()
        .0
        .insert(
            PLAYER,
            crate::model::npc::AggroInfo {
                hate: 500.0,
                damage: 0.0,
            },
        );
    let shift = Skill {
        id: 489,
        level: 1,
        affect_range: 1000,
        effect_range: -1,
        effects: vec![SkillEffect::TransferHate { chance: 100 }],
        ..Default::default()
    };
    world.force_rolls([0; 16]);
    apply_skill_effects(&mut world, PLAYER, decoy, &shift);
    world.clear_forced_rolls();
    let aggro = world
        .objects
        .get_component::<crate::model::npc::AggroList>(&MOB)
        .unwrap();
    assert_eq!(aggro.0.get(&PLAYER).map_or(0.0, |i| i.hate), 0.0);
    assert_eq!(aggro.0.get(&decoy).map(|i| i.hate), Some(500.0));
}

/// `CallSkillOnEnemyDeath`: a kill whose last skill was the attack skill
/// trigger-casts the reward on the killer.
#[test]
fn call_skill_on_enemy_death_needs_the_last_skill() {
    use crate::model::skill::effects::VitalModify;
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let mut reward = modify_vital(99_210, VitalModify::Set, 1);
    reward.target_type = TargetType::Self_;
    world.data.skill_data.insert_for_test(reward);
    let listener = carrier(
        &mut world,
        99_211,
        SkillEffect::CallSkillOnEnemyDeath {
            chance: 100,
            skill: (99_210, 1),
            attack_skill: (99_212, 1),
        },
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &listener);
    let kill = |world: &mut World| {
        set_pools(world, PLAYER, 3000.0, 3000.0);
        world.force_rolls([0; 16]);
        crate::game_loop::skills::effects::fire_kill_triggers(world, PLAYER, MOB);
        world.clear_forced_rolls();
        pools(world, PLAYER)
    };
    assert_eq!(kill(&mut world), (3000.0, 3000.0));
    world.objects.add_components(
        &PLAYER,
        crate::model::components::skills::LastSkillUsed(99_212),
    );
    assert_eq!(kill(&mut world), (1.0, 1.0));
}

/// `Synergy`: with both optional songs on, each tick casts the party buff at
/// level `count − 1`; with one gone, the party buff is stopped.
#[test]
fn synergy_casts_the_party_buff_while_the_songs_last() {
    let (mut world, _rx) = world();
    for level in 1..=2 {
        world.data.skill_data.insert_for_test(Skill {
            id: 99_213,
            level,
            is_continuous: true,
            abnormal_time: 60,
            abnormal_level: level,
            abnormal_type: "TEST_SYNERGY".into(),
            target_type: TargetType::Self_,
            effects: vec![SkillEffect::Root],
            ..Default::default()
        });
    }
    let song_a = carrier(&mut world, 99_214, SkillEffect::Root);
    let song_b = carrier(&mut world, 99_215, SkillEffect::Root);
    let aura = carrier(
        &mut world,
        99_216,
        SkillEffect::Synergy {
            required_slots: vec!["TEST_99214".into()],
            optional_slots: vec!["TEST_99214".into(), "TEST_99215".into()],
            party_buff_skill_id: 99_213,
            skill_level_scale_to: 5,
            min_slot: 2,
            ticks: 5,
        },
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &song_a);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &song_b);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &aura);
    let tick = |world: &mut World| {
        crate::game_loop::skills::effects::handle_dam_over_time_tick(
            world, PLAYER, PLAYER, 99_216, 1,
        )
    };
    tick(&mut world);
    assert!(buffed(&world, PLAYER, 99_213));
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 99_215);
    tick(&mut world);
    assert!(!buffed(&world, PLAYER, 99_213));
}

/// `SkillTurningOverTime` breaks a cast on a landed roll, but never the
/// effector's own.
#[test]
fn skill_turning_breaks_the_targets_cast() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let casting = |world: &mut World, oid: i32| {
        world.objects.add_components(
            &oid,
            crate::model::components::combat::Casting(crate::model::CastState {
                skill_id: 1556,
                skill_level: 5,
                skill_sub_level: 0,
                target_object_id: oid,
                seq: 1,
                launched: false,
                cancel_ms: 0,
                cool_ms: 0,
                trigger_item_object_id: 0,
                from_item: false,
                item_potion: false,
            }),
        );
    };
    let turning = Skill {
        id: 51249,
        level: 1,
        ..Default::default()
    };
    casting(&mut world, MOB);
    casting(&mut world, PLAYER);
    world.force_rolls([0; 16]);
    crate::game_loop::skills::effects::control::skill_turning_tick(
        &mut world, PLAYER, PLAYER, &turning, 100, false,
    );
    crate::game_loop::skills::effects::control::skill_turning_tick(
        &mut world, PLAYER, MOB, &turning, 100, false,
    );
    world.clear_forced_rolls();
    let is_casting = |world: &World, oid: i32| {
        world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&oid)
    };
    assert!(is_casting(&world, PLAYER));
    assert!(!is_casting(&world, MOB));
}

/// The last combat effects parse off their dist carriers.
#[test]
fn last_combat_effects_parse() {
    let effects = |id: i32| skill(id, 1).effects;
    let gated: Vec<_> = effects(50406)
        .into_iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => m.gate.map(|g| (m.stat, m.amount, g)),
            _ => None,
        })
        .collect();
    assert_eq!(gated.len(), 6);
    assert!(gated.iter().all(|&(_, amount, _)| amount == 15.0));
    assert!(effects(82008).iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == crate::model::stats::Stat::StatBonusSkillCritical && m.amount == 2.0
    )));
    // `<percentage>` is not Java's key: the default 100 stands.
    assert!(effects(88116).iter().any(|e| matches!(
        e,
        SkillEffect::ExceedingPhysicalAttackSpeed { percent: 100 }
    )));
    assert!(effects(51248).iter().any(|e| matches!(
        e,
        SkillEffect::Disarmor { slot } if *slot == crate::data::item_data::SLOT_CHEST
    )));
    assert!(effects(47670).iter().any(|e| matches!(
        e,
        SkillEffect::DamageEnabledByClass { allowed_classes } if allowed_classes == &[88]
    )));
    assert!(
        effects(1473)
            .iter()
            .any(|e| matches!(e, SkillEffect::ConvertItem))
    );
    assert!(
        effects(89051)
            .iter()
            .any(|e| matches!(e, SkillEffect::Compelling))
    );
    assert!(
        effects(49006)
            .iter()
            .any(|e| matches!(e, SkillEffect::BlinkSwap))
    );
}

/// `AttackAttributeAdd` pumps the strongest attack element, FIRE when none.
#[test]
fn attack_attribute_add_pumps_the_strongest_element() {
    use crate::model::stats::Stat;
    let (mut world, _rx) = world();
    let power =
        |world: &World, stat| crate::game_loop::helpers::stat_value(world, PLAYER, stat, 0.0);
    let blessing = Skill {
        id: 99_301,
        level: 1,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_level: 1,
        abnormal_type: "TEST_99301".into(),
        effects: skill(50406, 1).effects,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(blessing.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &blessing);
    assert_eq!(power(&world, Stat::FirePower), 15.0);
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 99_301);

    let water = carrier(
        &mut world,
        99_302,
        SkillEffect::StatModifier(crate::model::skill::effects::StatModifierEffect {
            stat: Stat::WaterPower,
            amount: 30.0,
            ..Default::default()
        }),
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &water);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &blessing);
    assert_eq!(power(&world, Stat::WaterPower), 45.0);
    assert_eq!(power(&world, Stat::FirePower), 0.0);
}

/// `ExceedingPhysicalAttackSpeed`: under the cap the speed doubles at 100 %;
/// past it the speed stops at the cap and P.Atk is multiplied.
#[test]
fn exceeding_attack_speed_spills_into_p_atk() {
    use crate::model::components::stats::CombatStats;
    let (mut world, _rx) = world();
    let combat = |world: &World| *world.objects.get_component::<CombatStats>(&PLAYER).unwrap();
    let haste = |percent| Skill {
        id: 99_303,
        level: 1,
        effects: vec![SkillEffect::ExceedingPhysicalAttackSpeed { percent }],
        ..Default::default()
    };
    let before = combat(&world);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &haste(100));
    assert_eq!(combat(&world).p_atk_spd, before.p_atk_spd * 2);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &haste(1000));
    let after = combat(&world);
    assert_eq!(
        f64::from(after.p_atk_spd),
        world.data.combat_caps.max_p_atk_speed
    );
    assert!(
        after.p_atk > before.p_atk * 10.0,
        "{} vs {}",
        after.p_atk,
        before.p_atk
    );
}

/// Put `template` on the player; returns the instance's object id.
fn wear(
    world: &mut World,
    template: crate::data::item_data::template::ItemTemplate,
    enchant: i32,
) -> i32 {
    let item_id = template.item_id;
    world.data.item_data.insert_for_test(template);
    let World { objects, data, .. } = world;
    let inv = objects
        .get_component_mut::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap();
    let oid = inv.add_item(&data.item_data, 0x5100_0000 + item_id, item_id, 1);
    inv.set_enchant_level(oid, enchant);
    let changed = inv.equip_item(
        &data.item_data,
        oid,
        crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    assert!(!changed.is_empty());
    oid
}

fn worn_item(world: &World, slot: crate::model::inventory::PaperdollSlot) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .and_then(|inv| inv.paperdoll_item(slot))
        .map(|i| (i.item_id, i.enchant_level))
}

/// `Disarmor` takes the chest off for the buff and puts it back after.
#[test]
fn disarmor_takes_the_chest_off_for_the_buff() {
    use crate::data::item_data::kinds::ItemKind;
    use crate::model::inventory::PaperdollSlot;
    let (mut world, _rx) = world();
    let chest = crate::game_loop::tests::skill_shield_tests::gear(
        7801,
        ItemKind::Armor,
        crate::data::item_data::SLOT_CHEST,
    );
    wear(&mut world, chest, 0);
    let strip = carrier(
        &mut world,
        99_304,
        SkillEffect::Disarmor {
            slot: crate::data::item_data::SLOT_CHEST,
        },
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &strip);
    assert_eq!(worn_item(&world, PaperdollSlot::Chest), None);
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, 99_304);
    assert_eq!(worn_item(&world, PaperdollSlot::Chest), Some((7801, 0)));
}

/// `ConvertItem` swaps the weapon for its change id, keeping the enchant.
#[test]
fn convert_item_changes_the_weapon() {
    use crate::data::item_data::kinds::ItemKind;
    use crate::model::inventory::PaperdollSlot;
    let (mut world, _rx) = world();
    let gear = crate::game_loop::tests::skill_shield_tests::gear;
    world.data.item_data.insert_for_test(gear(
        7803,
        ItemKind::Weapon,
        crate::data::item_data::SLOT_R_HAND,
    ));
    let mut sword = gear(7802, ItemKind::Weapon, crate::data::item_data::SLOT_R_HAND);
    sword.change_weapon_id = 7803;
    wear(&mut world, sword, 5);
    let convert = Skill {
        id: 1473,
        level: 1,
        effects: vec![SkillEffect::ConvertItem],
        ..Default::default()
    };
    apply_skill_effects(&mut world, PLAYER, PLAYER, &convert);
    assert_eq!(worn_item(&world, PaperdollSlot::RHand), Some((7803, 5)));
    let inv = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap();
    assert!(inv.items().iter().all(|i| i.item_id != 7802));
}

/// `DamageEnabledByClass` never changes the damage, but after an earlier
/// listener's return it stops the ones behind it.
#[test]
fn damage_enabled_by_class_only_aborts_later_listeners() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let reduce = |world: &mut World, id, amount| {
        carrier(world, id, SkillEffect::ReduceDamage { amount, per: false })
    };
    let first = reduce(&mut world, 99_305, 100.0);
    let gate = carrier(
        &mut world,
        99_306,
        SkillEffect::DamageEnabledByClass {
            allowed_classes: Vec::new(),
        },
    );
    let last = reduce(&mut world, 99_307, 300.0);
    let taken = |world: &mut World| {
        set_pools(world, PLAYER, 5000.0, 0.0);
        world
            .objects
            .get_component_mut::<crate::model::components::stats::PlayerVitals>(&PLAYER)
            .unwrap()
            .cur_cp = 0.0;
        hit(world, 1000.0);
        5000.0 - pools(world, PLAYER).0
    };
    // Alone, or first in line: kept but not an override, so the hit is whole
    // — and the reductions behind it still override it.
    apply_skill_effects(&mut world, PLAYER, PLAYER, &gate);
    assert_eq!(taken(&mut world), 1000.0);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &first);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &last);
    assert_eq!(taken(&mut world), 700.0);
    // Between `first` and `last`: its abort stops `last` from running.
    for id in [99_306, 99_307] {
        crate::game_loop::skills::effects::handle_buff_expire(&mut world, PLAYER, id);
    }
    apply_skill_effects(&mut world, PLAYER, PLAYER, &gate);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &last);
    let order: Vec<i32> = crate::game_loop::skills::effects::started_skills(&world, PLAYER)
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(order, [99_305, 99_306, 99_307]);
    assert_eq!(taken(&mut world), 900.0);
}

/// `Compelling` sends the mob running to the caster.
#[test]
fn compelling_runs_the_target_to_the_caster() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 400);
    let pull = carrier(&mut world, 99_308, SkillEffect::Compelling);
    apply_skill_effects(&mut world, PLAYER, MOB, &pull);
    let ai = world
        .objects
        .get_component::<crate::model::npc::NpcAi>(&MOB)
        .unwrap();
    assert_eq!(ai.intention, crate::model::npc::NpcIntention::MoveTo);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::stats::Speeds>(&MOB)
            .unwrap()
            .running
    );
}

/// `BlinkSwap` trades the two places.
#[test]
fn blink_swap_trades_places() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 300);
    let (me, it) = (pos(&world, PLAYER), pos(&world, MOB));
    let swap = Skill {
        id: 49006,
        level: 1,
        effects: vec![SkillEffect::BlinkSwap],
        ..Default::default()
    };
    apply_skill_effects(&mut world, PLAYER, MOB, &swap);
    assert_eq!((pos(&world, PLAYER).x, pos(&world, PLAYER).y), (it.x, it.y));
    assert_eq!((pos(&world, MOB).x, pos(&world, MOB).y), (me.x, me.y));
}

// ---- E13.1d: agathions, Ride, TakeCastleStart, the last conditions -------

/// The E13.1d carriers parse onto their variants, and `<petEffects>` (no
/// Java `EffectScope`) builds nothing.
#[test]
fn agathion_ride_and_castle_effects_parse() {
    assert!(matches!(
        skill(3268, 1).effects.as_slice(),
        [SkillEffect::SummonAgathion { npc_id }] if *npc_id > 0
    ));
    assert!(matches!(
        skill(3267, 1).effects.as_slice(),
        [SkillEffect::UnsummonAgathion]
    ));
    assert!(matches!(
        skill(40140, 1).effects.as_slice(),
        [SkillEffect::Ride { npc_id: 15955 }]
    ));
    // Seal of Ruler announces as the cast starts, then engraves.
    assert!(matches!(
        skill(19034, 1).start_effects.as_slice(),
        [SkillEffect::TakeCastleStart]
    ));
    assert!(
        skill(87371, 2)
            .conditions
            .contains(&SkillCondition::TargetNotAffectedBySkill {
                skill_id: 87373,
                skill_level: -1,
            })
    );
    assert!(skill(42, 1).conditions.contains(&SkillCondition::OpSweeper));
    // Einhasad's Pendant: only its `<petEffects>` mention MaxHp.
    let pendant = skill(50341, 1);
    let all = pendant.effects.iter().chain(&pendant.self_effects);
    assert!(all.clone().all(|e| !format!("{e:?}").contains("MaxHp")));
}

/// The agathion id `ExUserInfoCubic` carries for `oid`, if one was sent.
fn sent_agathion(out: &[Vec<u8>], oid: i32) -> Option<i32> {
    out.iter()
        .filter(|p| is_ex(p, server_packets::opcodes::EX_USER_INFO_CUBIC))
        .find(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()) == oid)
        .map(|p| i32::from_le_bytes(p[7..11].try_into().unwrap()))
}

fn agathion_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .unwrap()
        .agathion_id
}

/// `SummonAgathion` sets the id and shows it, `OpNeedAgathion` then passes,
/// `UnsummonAgathion` takes it back, and death clears it silently.
#[test]
fn an_agathion_comes_and_goes() {
    let (mut world, mut rx) = world();
    let need = [SkillCondition::NeedAgathion];
    assert!(!check_for_test(&world, PLAYER, PLAYER, &need));

    let summon = carrier(
        &mut world,
        99_401,
        SkillEffect::SummonAgathion { npc_id: 1594 },
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    assert_eq!(agathion_of(&world, PLAYER), 1594);
    assert_eq!(sent_agathion(&drain(&mut rx), PLAYER), Some(1594));
    assert!(check_for_test(&world, PLAYER, PLAYER, &need));

    let unsummon = carrier(&mut world, 99_402, SkillEffect::UnsummonAgathion);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &unsummon);
    assert_eq!(agathion_of(&world, PLAYER), 0);
    assert_eq!(sent_agathion(&drain(&mut rx), PLAYER), Some(0));
    // Nothing to unsummon: no packet.
    apply_skill_effects(&mut world, PLAYER, PLAYER, &unsummon);
    assert_eq!(sent_agathion(&drain(&mut rx), PLAYER), None);

    apply_skill_effects(&mut world, PLAYER, PLAYER, &summon);
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, PLAYER);
    assert_eq!(agathion_of(&world, PLAYER), 0);
}

/// `Ride` is `mount(npcId, 0, false)`: the wyvern's mount type, no feed clock.
#[test]
fn ride_mounts_the_wyvern_without_a_feed_clock() {
    let (mut world, _rx) = world();
    world
        .data
        .categories
        .insert_for_test("WYVERN_GROUP", &[15955]);
    let ride = carrier(&mut world, 99_403, SkillEffect::Ride { npc_id: 15955 });
    apply_skill_effects(&mut world, PLAYER, PLAYER, &ride);
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert!(p.is_mounted());
    assert_eq!((p.mount_npc_id, p.mount_type), (15955, 2));
    assert_eq!(p.mount_feed, 0);
}

/// `TakeCastleStart` tells the defenders — not the attackers — while the
/// siege on the effected's castle is in progress, and nobody otherwise.
#[test]
fn take_castle_start_warns_the_defenders() {
    use crate::model::siege::{Siege, SiegeClan, SiegeClanType};
    const CASTLE: i32 = 1;
    let (mut world, mut rx) = world();
    let mut other_rx = ingame_caster(&mut world, 2, OTHER, 100, 0);
    insert_siege_zone(&mut world, CASTLE, -5000, 5000, -5000, 5000);
    for (clan_id, oid) in [(71, OTHER), (72, PLAYER)] {
        let mut clan = test_clan(clan_id, oid);
        clan.members.push(clan_member(oid, "m"));
        world.clans.insert(clan_id, clan);
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = clan_id;
    }
    let mut siege = Siege::new(CASTLE);
    siege.clans = vec![
        SiegeClan {
            clan_id: 71,
            kind: SiegeClanType::Defender,
        },
        SiegeClan {
            clan_id: 72,
            kind: SiegeClanType::Attacker,
        },
    ];
    world.sieges.insert(CASTLE, siege);
    let seal = carrier(&mut world, 99_404, SkillEffect::TakeCastleStart);
    let started = sm_ids::THE_OPPOSING_CLAN_HAS_STARTED_S1;

    apply_skill_effects(&mut world, PLAYER, PLAYER, &seal);
    assert!(
        !has_sm(&drain(&mut other_rx), started),
        "no siege in progress"
    );

    world.sieges.get_mut(&CASTLE).unwrap().in_progress = true;
    drain(&mut rx);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &seal);
    assert!(
        has_sm(&drain(&mut other_rx), started),
        "the defender hears it"
    );
    assert!(!has_sm(&drain(&mut rx), started), "the attacker does not");
}

/// `OpSweeper` on a spoiled corpse: someone else's spoil is refused with "no
/// priority rights"; no room for the loot sends both inventory lines; and the
/// effect itself stays silent when the loot does not fit.
#[test]
fn op_sweeper_speaks_and_the_sweep_stays_quiet() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&MOB)
        .unwrap()
        .dead = true;
    {
        let npc = world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&MOB)
            .unwrap();
        npc.spoiler_object_id = OTHER;
        npc.sweep_items = Some(vec![(57, 1)]);
    }
    let cond = [SkillCondition::OpSweeper];
    let sweeper = Skill {
        id: 42,
        level: 1,
        conditions: cond.to_vec(),
        effects: vec![SkillEffect::Sweeper],
        ..Default::default()
    };
    let check = |world: &World| {
        refusal_sms(&crate::game_loop::skills::conditions::check_cast(
            world, PLAYER, &sweeper, MOB,
        ))
    };
    assert_eq!(
        check(&world),
        [sm_ids::THERE_ARE_NO_PRIORITY_RIGHTS_ON_A_SWEEPER]
    );

    world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&MOB)
        .unwrap()
        .spoiler_object_id = PLAYER;
    assert!(check_for_test(&world, PLAYER, MOB, &cond));

    // A full bag: no slot for a line the sweeper does not already hold.
    let limit = crate::game_loop::stats::weight::inventory_limit(&world, PLAYER);
    for i in 0..limit {
        give_item(&mut world, PLAYER, 0x5000_0000 + i, 1, 1);
    }
    assert_eq!(
        check(&world),
        [
            sm_ids::YOUR_INVENTORY_IS_FULL,
            sm_ids::WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE,
        ]
    );
    drain(&mut rx);
    apply_skill_effects(&mut world, PLAYER, MOB, &sweeper);
    assert!(
        !has_sm(&drain(&mut rx), sm_ids::YOUR_INVENTORY_IS_FULL),
        "Java's effect is silent"
    );
    assert!(
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&MOB)
            .unwrap()
            .sweep_items
            .is_some(),
        "the loot stays on the corpse"
    );
}

/// `TargetNotAffectedBySkill`: refused once the target carries the buff, and
/// for a target that is no creature.
#[test]
fn target_not_affected_by_skill_reads_the_target() {
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    let cond = [SkillCondition::TargetNotAffectedBySkill {
        skill_id: PIRATE_TRANSFORMATION,
        skill_level: -1,
    }];
    assert!(check_for_test(&world, PLAYER, MOB, &cond));
    give_flag_buff(&mut world, MOB, PIRATE_TRANSFORMATION, 0);
    assert!(!check_for_test(&world, PLAYER, MOB, &cond));
    // The caster's own buffs are not what it reads.
    assert!(!check_for_test(&world, MOB, MOB, &cond));
    assert!(check_for_test(&world, MOB, PLAYER, &cond));
    assert!(!check_for_test(&world, PLAYER, 0, &cond), "no target");
}

fn option_skill_level(world: &World, oid: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<crate::model::components::skills::OptionSkills>(&oid)
        .and_then(|o| o.0.get(&skill_id).copied())
}

/// `AgathionData`: Agathion Aries worn in the first slot gives its four main
/// skills at +0; an enchant with no row takes them away and coming back gives
/// them again; taking it off removes them.
#[test]
fn a_worn_agathion_gives_its_skills() {
    use crate::model::inventory::{Inventory, OpenSlots};
    const ARIES: i32 = 90895;
    const ARIES_OID: i32 = 0x4800_0101;
    const MAIN: [i32; 4] = [51030, 51031, 51032, 51033];
    let (mut world, _rx) = world();
    world.data.item_data = dist::items_owned();
    world.data.agathions = crate::data::agathion_data::AgathionData::load_from(
        crate::data::DIST_GAME,
        dist::items(),
        dist::skills(),
    );
    for id in MAIN {
        world.data.skill_data.insert_for_test(skill(id, 1));
    }
    give_item(&mut world, PLAYER, ARIES_OID, ARIES, 1);
    let changed = {
        let World { objects, data, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap()
            .equip_item(&data.item_data, ARIES_OID, OpenSlots::BEFORE_ENTER_WORLD)
    };
    crate::game_loop::items::finish_equip_change(&mut world, CID, PLAYER, &changed);
    for id in MAIN {
        assert_eq!(
            option_skill_level(&world, PLAYER, id),
            Some(1),
            "skill {id}"
        );
    }

    crate::game_loop::items::agathion::set_item_enchant(&mut world, PLAYER, ARIES_OID, 1);
    assert_eq!(
        option_skill_level(&world, PLAYER, MAIN[0]),
        None,
        "+1 has no row"
    );
    crate::game_loop::items::agathion::set_item_enchant(&mut world, PLAYER, ARIES_OID, 0);
    assert_eq!(option_skill_level(&world, PLAYER, MAIN[0]), Some(1));

    let changed = world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .unequip_item(ARIES_OID);
    crate::game_loop::items::finish_equip_change(&mut world, CID, PLAYER, &changed);
    for id in MAIN {
        assert_eq!(option_skill_level(&world, PLAYER, id), None, "skill {id}");
    }
}
