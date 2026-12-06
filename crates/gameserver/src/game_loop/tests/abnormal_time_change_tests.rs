//! `AbnormalTimeChange` and `Faceoff`, from the Essence branch.
//!
//! Reset (11783) restarts a target's debuffs; Devil's Sway (11095) only those
//! of its slots. Faceoff (10320) keeps anyone else's heals off its bearer.

use super::*;
use crate::model::components::skills::Buffs;
use crate::model::components::stats::Vitals;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;

fn world() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, ..) = cast_test_world();
    let a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let b = ingame_caster(&mut world, 2, OTHER, 50, 0);
    (world, [a, b])
}

/// A dispellable 30 s copy of Might under its own id and slot.
fn timed(world: &mut World, id: i32, abnormal_type: &str, debuff: bool) -> Skill {
    let mut s = dist::skills().get(1068, 1).unwrap().clone();
    s.id = id;
    s.abnormal_time = 30;
    s.abnormal_type = abnormal_type.into();
    s.can_be_dispelled = true;
    s.is_debuff = debuff;
    s.activate_rate = -1;
    world.data.skill_data.insert_for_test(s.clone());
    s
}

fn expiry(world: &World, id: i32) -> Option<u64> {
    world
        .objects
        .get_component::<Buffs>(&PLAYER)?
        .0
        .iter()
        .find(|b| b.skill_id == id)
        .map(|b| b.expires_at_tick)
}

fn time_change(slots: &[&str], time: i32, debuff: bool) -> Skill {
    Skill {
        id: 9730,
        level: 1,
        effects: vec![SkillEffect::AbnormalTimeChange {
            slots: slots.iter().map(|s| s.to_string()).collect(),
            time,
            debuff,
        }],
        ..Default::default()
    }
}

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    let sway = skills.get(11095, 1).unwrap();
    assert!(matches!(
        sway.effects.as_slice(),
        [SkillEffect::AbnormalTimeChange { slots, time: -1, debuff: true }]
            if slots.len() == 9 && slots.contains(&"STUN".to_string())
    ));
    let reset = skills.get(11783, 1).unwrap();
    assert!(matches!(
        reset.effects.as_slice(),
        [SkillEffect::AbnormalTimeChange { slots, debuff: true, .. }] if slots.is_empty()
    ));
}

/// `DEBUFF` with no slots (Reset): each debuff restarts from its full
/// duration; a buff is left alone.
#[test]
fn reset_restarts_the_debuffs() {
    let (mut world, _rx) = world();
    let debuff = timed(&mut world, 9731, "STUN", true);
    let buff = timed(&mut world, 9732, "PA_UP", false);
    effects::apply_skill_effects(&mut world, OTHER, PLAYER, &debuff);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &buff);
    let buff_expiry = expiry(&world, 9732).unwrap();
    advance_ticks(&mut world, 100);

    effects::apply_skill_effects(&mut world, OTHER, PLAYER, &time_change(&[], -1, true));
    assert_eq!(expiry(&world, 9731), Some(world.tick + 300));
    assert_eq!(expiry(&world, 9732), Some(buff_expiry));
}

/// `DIFF` adds its seconds to what is left of the listed slots' effects.
#[test]
fn diff_extends_the_listed_slots() {
    let (mut world, _rx) = world();
    let up = timed(&mut world, 9733, "PA_UP", false);
    let other = timed(&mut world, 9734, "MA_UP", false);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &up);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &other);
    let other_expiry = expiry(&world, 9734).unwrap();
    advance_ticks(&mut world, 100);

    effects::apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &time_change(&["PA_UP"], 20, false),
    );
    // 20 s left plus 20.
    assert_eq!(expiry(&world, 9733), Some(world.tick + 400));
    assert_eq!(expiry(&world, 9734), Some(other_expiry));
    advance_ticks(&mut world, 250);
    assert!(expiry(&world, 9733).is_some(), "outlived its first expiry");
}

/// F28: Beat Extension leaves `mode` at `DEBUFF` and names buff slots; the
/// port resets those buffs where Java's `getDebuffs()` found nothing.
#[test]
fn beat_extension_resets_the_drum_buffs() {
    let (mut world, _rx) = world();
    let drum = timed(&mut world, 9735, "ENCHANTER_MOD", false);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &drum);
    advance_ticks(&mut world, 100);
    let beat = dist::skills().get(19507, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &beat);
    assert_eq!(expiry(&world, 9735), Some(world.tick + 300));
}

fn hp(world: &World) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp
}

/// Faceoff: another player's `Heal` does nothing to the bearer; their own
/// still lands.
#[test]
fn faceoff_refuses_someone_elses_heal() {
    let (mut world, _rx) = world();
    let faceoff = dist::skills().get(10320, 1).unwrap().clone();
    assert!(
        faceoff
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Faceoff))
    );
    world.data.skill_data.insert_for_test(faceoff.clone());
    world.force_rolls([0; 8]);
    effects::apply_continuous_effects(&mut world, OTHER, PLAYER, &faceoff, None);
    assert!(
        crate::game_loop::abnormal::flags_of(&world, PLAYER)
            & crate::model::skill::effect_flag::FACEOFF
            != 0
    );
    let heal = Skill {
        id: 9736,
        level: 1,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    };
    {
        let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
        (v.max_hp, v.cur_hp) = (5000, 1000.0);
    }
    effects::apply_skill_effects(&mut world, OTHER, PLAYER, &heal);
    assert_eq!(hp(&world), 1000.0);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    assert!(hp(&world) > 1000.0);
}
