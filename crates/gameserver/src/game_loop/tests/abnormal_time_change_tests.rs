//! `AbnormalTimeChange` and `Faceoff`, from the Essence branch.
//!
//! Reset (11783) restarts a target's debuffs; Devil's Sway (11095) only those
//! of its slots. Faceoff (10320) keeps anyone else's heals off its bearer.

use super::*;
use data::model::components::skills::Buffs;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;

/// Two casters 50 apart, and what each is sent.
pub(crate) fn world() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    with_two_casters(cast_test_world().0, PLAYER, OTHER, 50)
}

/// A dispellable 30 s stat buff (or debuff) under its own id and slot.
fn timed(world: &mut World, id: i32, abnormal_type: &str, debuff: bool) -> Skill {
    let s = Skill {
        id,
        abnormal_time: 30,
        abnormal_type: abnormal_type.into(),
        is_debuff: debuff,
        effects: vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(s.clone());
    s
}

/// When the player's `id` buff runs out.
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
            slots: slots.iter().map(std::string::ToString::to_string).collect(),
            time,
            debuff,
        }],
        ..Default::default()
    }
}

/// `AbnormalTimeChange` moves the expiry of the effects it is about, and of no
/// other: `(case, caster, its effect, the other effect, slots, time, debuff,
/// seconds left)`, ten seconds after both landed for thirty.
#[test]
fn a_time_change_moves_only_the_effects_it_names() {
    for (case, by, (id, slot, debuff), (other_id, other_slot), change, left) in [
        (
            "`DEBUFF` with no slots (Reset): each debuff restarts, a buff does not",
            OTHER,
            (9731, "STUN", true),
            (9732, "PA_UP"),
            time_change(&[], -1, true),
            30,
        ),
        (
            "`DIFF` adds its seconds to what is left of the listed slots: 20 + 20",
            PLAYER,
            (9733, "PA_UP", false),
            (9734, "MA_UP"),
            time_change(&["PA_UP"], 20, false),
            40,
        ),
        (
            // Java's `getDebuffs()` found nothing.
            "F28: Beat Extension leaves `mode` at `DEBUFF` and names buff slots",
            PLAYER,
            (9735, "ENCHANTER_MOD", false),
            (9737, "PA_UP"),
            time_change(&["ENCHANTER_MOD"], -1, true),
            30,
        ),
    ] {
        let (mut world, _rx) = world();
        let named = timed(&mut world, id, slot, debuff);
        let other = timed(&mut world, other_id, other_slot, false);
        effects::apply_skill_effects(&mut world, by, PLAYER, &named);
        effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &other);
        let other_expiry = expiry(&world, other_id);
        assert!(other_expiry.is_some(), "{case}");
        advance_ticks(&mut world, 100);

        effects::apply_skill_effects(&mut world, by, PLAYER, &change);
        assert_eq!(expiry(&world, id), Some(world.tick + left * 10), "{case}");
        assert_eq!(expiry(&world, other_id), other_expiry, "{case}");
        advance_ticks(&mut world, 250);
        let up = expiry(&world, id).is_some();
        assert!(up, "outlived its first expiry: {case}");
    }
}

/// Faceoff: another player's `Heal` does nothing to the bearer; their own
/// still lands.
#[test]
fn faceoff_refuses_someone_elses_heal() {
    let (mut world, _rx) = world();
    let faceoff = Skill {
        id: 9738,
        abnormal_time: 30,
        abnormal_type: "TEST_FACEOFF".into(),
        effects: vec![SkillEffect::Faceoff],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(faceoff.clone());
    effects::apply_continuous_effects(&mut world, OTHER, PLAYER, &faceoff, None);
    assert!(
        crate::game_loop::skills::abnormal::flags_of(&world, PLAYER)
            & data::model::skill::effect_flag::FACEOFF
            != 0
    );
    let heal = Skill {
        id: 9736,
        level: 1,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    };
    let v = world.vitals_mut(PLAYER);
    (v.max_hp, v.cur_hp) = (5000, 1000.0);
    effects::apply_skill_effects(&mut world, OTHER, PLAYER, &heal);
    assert_eq!(hp(&world, PLAYER), 1000.0);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    assert!(hp(&world, PLAYER) > 1000.0);
}
