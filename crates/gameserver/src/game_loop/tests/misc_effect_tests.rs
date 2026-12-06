//! `AutoAttackDamageBonus`, `CallRandomSkill`, `CheapShot` and
//! `HairAccessorySet`, from the Essence branch.

use super::*;
use crate::model::components::player::{HAIR_ACCESSORY_ENABLED, PlayerVariables};
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    // Steel Mind: +400 % auto-attack damage.
    assert!(effects_of(30520).iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == Stat::AutoAttackDamageBonus
                && m.mode == StatModifierType::Per
                && m.amount == 400.0
    )));
    // Coin of Maphr.
    assert!(effects_of(19306).iter().any(|e| matches!(
        e,
        SkillEffect::CallRandomSkill { skills } if skills == &[(19307, 1), (19308, 1)]
    )));
    assert!(
        effects_of(946)
            .iter()
            .any(|e| matches!(e, SkillEffect::CheapShot))
    );
    assert!(
        effects_of(17192)
            .iter()
            .any(|e| matches!(e, SkillEffect::HairAccessorySet))
    );
}

/// `AUTO_ATTACK_DAMAGE_BONUS` is the swing's last multiplier.
#[test]
fn auto_attack_damage_bonus_multiplies_the_swing() {
    let hit = |bonus| {
        crate::model::formulas::physical::calc_auto_attack_damage(
            100.0,
            1.0,
            crate::model::movement::Position::Front,
            50.0,
            false,
            Default::default(),
            false,
            1.0,
            false,
            1.0,
            1.0,
            1.0,
            bonus,
        )
    };
    assert_eq!(hit(5.0), hit(1.0) * 5.0);
}

/// Silent Mind is a passive: knowing it makes shots free.
#[test]
fn silent_mind_makes_shots_free() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    assert!(!effects::is_cheap_shot(&world, PLAYER));
    let silent_mind = dist::skills().get(946, 1).unwrap().clone();
    learn_skill(&mut world, PLAYER, &silent_mind);
    assert!(effects::is_cheap_shot(&world, PLAYER));
}

/// Change Hair Accessory flips the variable, shown by default, and says so.
#[test]
fn hair_accessory_set_toggles_the_look() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let skill = dist::skills().get(17192, 1).unwrap().clone();
    let shown = |w: &World| {
        w.objects
            .get_component::<PlayerVariables>(&PLAYER)
            .is_none_or(|v| v.get_bool(HAIR_ACCESSORY_ENABLED, true))
    };
    assert!(shown(&world));
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert!(!shown(&world));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::HAIR_ACCESSORIES_WILL_NO_LONGER_BE_DISPLAYED
    ));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert!(shown(&world));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::HAIR_ACCESSORIES_WILL_BE_DISPLAYED_FROM_NOW_ON
    ));
}
