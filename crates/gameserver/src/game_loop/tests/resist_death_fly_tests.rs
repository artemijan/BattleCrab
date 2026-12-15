//! `InstantKillResist`, `IgnoreDeath` and `FlyAway`, from Salvation's Java
//! (Essence has none of them). `EnableCloak` is in `armor_set_tests`.

use super::*;
use crate::model::components::stats::StatModifiers;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;
use crate::model::stats::{Stat, StatModifierType};

const ATTACKER: i32 = 3001;
const VICTIM: i32 = 3002;

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    // The Half-kill/Lethal Strike Resistance talisman's active: a flat +30.
    assert!(effects_of(13367).iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == Stat::InstantKillResist && m.mode == StatModifierType::Diff && m.amount == 30.0
    )));
    assert!(
        effects_of(10022)
            .iter()
            .any(|e| matches!(e, SkillEffect::IgnoreDeath))
    );
    assert!(
        effects_of(1672)
            .iter()
            .any(|e| matches!(e, SkillEffect::FlyAway { radius: 300 }))
    );
}

fn two_players() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = combat_test_world();
    let a = ingame_caster(&mut world, 1, ATTACKER, 0, 0);
    let b = ingame_caster(&mut world, 2, VICTIM, 50, 0);
    (world, a, b)
}

fn lethal() -> Skill {
    Skill {
        id: 9820,
        level: 1,
        magic_level: 99,
        operate_type: OperateType::Active,
        effects: vec![SkillEffect::Lethal {
            full_lethal: 100.0,
            half_lethal: 0.0,
        }],
        ..Default::default()
    }
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

/// `INSTANT_KILL_RESIST` 100 always evades: the victim reads "has evaded",
/// the attacker "went astray", and nothing is executed.
#[test]
fn instant_kill_resist_evades_a_lethal_strike() {
    let (mut world, mut a, mut b) = two_players();
    world
        .objects
        .get_component_mut::<StatModifiers>(&VICTIM)
        .unwrap()
        .add
        .insert(Stat::InstantKillResist, 100.0);
    let before = hp(&world, VICTIM);
    drain(&mut a);
    drain(&mut b);
    effects::apply_skill_effects(&mut world, ATTACKER, VICTIM, &lethal());
    assert_eq!(hp(&world, VICTIM), before);
    assert!(has_sm(
        &drain(&mut b),
        server_packets::sm_ids::C1_HAS_EVADED_C2_S_ATTACK
    ));
    assert!(has_sm(
        &drain(&mut a),
        server_packets::sm_ids::C1_S_ATTACK_WENT_ASTRAY
    ));
}

/// With no resist the same strike executes.
#[test]
fn without_the_resist_the_strike_lands() {
    let (mut world, _a, mut b) = two_players();
    drain(&mut b);
    effects::apply_skill_effects(&mut world, ATTACKER, VICTIM, &lethal());
    assert_eq!(hp(&world, VICTIM), 1.0);
    assert!(has_sm(
        &drain(&mut b),
        server_packets::sm_ids::LETHAL_STRIKE
    ));
}

fn ignore_death() -> Skill {
    Skill {
        id: 9821,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_type: "TEST_IGNORE_DEATH".into(),
        activate_rate: -1,
        effects: vec![SkillEffect::IgnoreDeath],
        ..Default::default()
    }
}

/// `IgnoreDeath` makes the bearer undying: a killing blow leaves 1 HP, for a
/// player and for an NPC (Mass Servitor Ultimate Defense covers servitors).
#[test]
fn ignore_death_floors_a_killing_blow_at_one_hp() {
    let (mut world, _a, _b) = two_players();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let skill = ignore_death();
    world.data.skill_data.insert_for_test(skill.clone());
    for oid in [VICTIM, NPC_OID] {
        effects::apply_skill_effects(&mut world, ATTACKER, oid, &skill);
    }

    crate::game_loop::combat::player_receive_damage(&mut world, VICTIM, ATTACKER, 1e9);
    assert_eq!(hp(&world, VICTIM), 1.0);
    assert!(!crate::game_loop::helpers::is_dead(&world, VICTIM));

    crate::game_loop::combat::npc_receive_damage(
        &mut world,
        NPC_OID,
        ATTACKER,
        1e9,
        crate::game_loop::combat::DamageHit::default(),
    );
    assert_eq!(hp(&world, NPC_OID), 1.0);
    assert!(!crate::game_loop::helpers::is_dead(&world, NPC_OID));
}

/// Gust throws a creature to the effector's radius + its own + 300 away,
/// straight out from the effector.
#[test]
fn fly_away_throws_to_the_radius_along_the_line() {
    let (mut world, _a, _b) = two_players();
    let r = |w: &World, oid: i32| {
        crate::game_loop::combat::combatant(w, oid).map_or(0.0, |c| c.collision_radius)
    };
    let n_radius = r(&world, ATTACKER) + r(&world, VICTIM) + 300.0;
    let gust = dist::skills().get(1672, 1).unwrap().clone();
    let fly: Vec<_> = gust
        .effects
        .iter()
        .filter(|e| matches!(e, SkillEffect::FlyAway { .. }))
        .cloned()
        .collect();
    let skill = Skill {
        effects: fly,
        ..gust
    };
    effects::apply_skill_effects(&mut world, ATTACKER, VICTIM, &skill);
    let at = crate::game_loop::space::position::maybe_position(&world, VICTIM).unwrap();
    assert_eq!((at.x, at.y), (n_radius as i32, 0));
}
