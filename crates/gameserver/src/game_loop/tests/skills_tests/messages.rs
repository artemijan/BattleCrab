//! `BuffInfo`'s start and finish system messages (`initializeEffects`,
//! `finishEffects`) and the finish types that pick them.

use super::*;
use crate::game_loop::skills::effects::{self, FinishType};
use model::skill::target::OperateType;
use server_packets::sm_ids;

fn sms(out: &[Vec<u8>]) -> Vec<i16> {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .map(|p| sm_id(p))
        .collect()
}

/// A caster in the world, entered (Java `hasEnteredWorld`), outbox drained.
fn entered_caster(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_caster(world, 1, 3001, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .entered_world = true;
    drain(&mut rx);
    rx
}

fn land(world: &mut World, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_skill_effects(world, 3001, 3001, skill);
}

#[test]
fn a_landed_buff_says_you_feel_the_effect_once_in_the_world() {
    let (mut world, ..) = cast_test_world();
    let mut rx = entered_caster(&mut world);
    land(&mut world, &synthetic_buff(9100, 1, "PA_UP", 1, 0));
    assert_eq!(sms(&drain(&mut rx)), vec![sm_ids::YOU_FEEL_THE_S1_EFFECT]);

    // Before EnterWorld nothing, unless `ShowEffectMessagesOnLogin`.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .entered_world = false;
    land(&mut world, &synthetic_buff(9101, 1, "MA_UP", 1, 0));
    assert!(sms(&drain(&mut rx)).is_empty());
    world.cfg.character.show_effect_messages_on_login = true;
    land(&mut world, &synthetic_buff(9102, 1, "SPEED_UP", 1, 0));
    assert_eq!(sms(&drain(&mut rx)), vec![sm_ids::YOU_FEEL_THE_S1_EFFECT]);
}

#[test]
fn hidden_aura_and_restored_buffs_land_silently() {
    let (mut world, ..) = cast_test_world();
    let mut rx = entered_caster(&mut world);
    let mut hidden = synthetic_buff(9110, 1, "PA_UP", 1, 0);
    hidden.hiding_messages = true;
    let mut aura = synthetic_buff(9111, 1, "MA_UP", 1, 0);
    aura.aura = true;
    land(&mut world, &hidden);
    land(&mut world, &aura);
    // `restoreEffects` applies with `instant = false`.
    let restored = synthetic_buff(9112, 1, "SPEED_UP", 1, 0);
    world.data.skill_data.insert_for_test(restored.clone());
    effects::restore_persisted_buffs(
        &mut world,
        3001,
        &[crate::db::SkillBuffRow {
            skill_id: 9112,
            skill_level: 1,
            remaining_time_secs: 50,
        }],
    );
    assert_eq!(live_buffs(&world, 3001).len(), 3);
    assert!(sms(&drain(&mut rx)).is_empty());

    // Nor does a hidden one say anything when it goes.
    effects::handle_buff_expire(&mut world, 3001, 9110);
    assert!(sms(&drain(&mut rx)).is_empty());
}

#[test]
fn a_toggle_says_used_and_aborted() {
    let (mut world, ..) = cast_test_world();
    let mut rx = entered_caster(&mut world);
    let mut toggle = synthetic_buff(9120, 1, "TOGGLE", 1, 0);
    toggle.operate_type = OperateType::Toggle;
    toggle.abnormal_time = 0;
    land(&mut world, &toggle);
    assert_eq!(sms(&drain(&mut rx)), vec![sm_ids::YOU_USE_S1]);
    effects::handle_buff_expire(&mut world, 3001, 9120);
    assert_eq!(sms(&drain(&mut rx)), vec![sm_ids::S1_HAS_BEEN_ABORTED]);
}

#[test]
fn the_finish_type_picks_worn_off_removed_or_nothing() {
    let (mut world, ..) = cast_test_world();
    let mut rx = entered_caster(&mut world);

    // The timer: `BuffFinishTask`, NORMAL.
    land(&mut world, &synthetic_buff(9130, 1, "PA_UP", 1, 0));
    drain(&mut rx);
    advance_ticks(&mut world, 1001);
    assert!(live_buffs(&world, 3001).is_empty());
    assert_eq!(sms(&drain(&mut rx)), vec![sm_ids::S1_HAS_WORN_OFF]);

    // Any other removal: REMOVED.
    land(&mut world, &synthetic_buff(9131, 1, "PA_UP", 1, 0));
    drain(&mut rx);
    effects::handle_buff_expire(&mut world, 3001, 9131);
    assert_eq!(
        sms(&drain(&mut rx)),
        vec![sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED]
    );

    // SILENT: nothing.
    land(&mut world, &synthetic_buff(9132, 1, "PA_UP", 1, 0));
    drain(&mut rx);
    effects::finish_buff(&mut world, 3001, 9132, FinishType::Silent);
    assert!(live_buffs(&world, 3001).is_empty());
    assert!(sms(&drain(&mut rx)).is_empty());
}

/// `EffectList.addActive` takes the stacked-over buff off with
/// `remove(existingInfo)` before the new one starts.
#[test]
fn a_stronger_buff_removes_the_weaker_one_first() {
    let (mut world, ..) = cast_test_world();
    let mut rx = entered_caster(&mut world);
    land(&mut world, &synthetic_buff(9140, 1, "PA_UP", 1, 0));
    drain(&mut rx);
    land(&mut world, &synthetic_buff(9141, 1, "PA_UP", 2, 0));
    assert_eq!(live_buffs(&world, 3001), vec![9141]);
    assert_eq!(
        sms(&drain(&mut rx)),
        vec![
            sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED,
            sm_ids::YOU_FEEL_THE_S1_EFFECT
        ]
    );
}

/// `ResurrectionSpecial.onExit` refuses its revive in an olympiad match; the
/// buff still comes off.
#[test]
fn a_buff_comes_off_inside_an_olympiad_match() {
    let (mut world, ..) = cast_test_world();
    let _rx = entered_caster(&mut world);
    start_olympiad_match(&mut world, 3001, 3002);
    land(&mut world, &synthetic_buff(9150, 1, "PA_UP", 1, 0));
    effects::handle_buff_expire(&mut world, 3001, 9150);
    assert!(live_buffs(&world, 3001).is_empty());
}

/// A stored toggle (Java's negative `getTime()`) comes back on at login.
#[test]
fn a_stored_toggle_restores_with_no_expiry() {
    let (mut world, ..) = cast_test_world();
    let _rx = entered_caster(&mut world);
    let mut toggle = synthetic_buff(9160, 1, "TOGGLE", 1, 0);
    toggle.operate_type = OperateType::Toggle;
    toggle.abnormal_time = 0;
    world.data.skill_data.insert_for_test(toggle);
    effects::restore_persisted_buffs(
        &mut world,
        3001,
        &[crate::db::SkillBuffRow {
            skill_id: 9160,
            skill_level: 1,
            remaining_time_secs: -1,
        }],
    );
    let buff = world.objects.get_component::<Buffs>(&3001).unwrap().0[0].clone();
    assert_eq!((buff.skill_id, buff.expires_at_tick), (9160, u64::MAX));
}
