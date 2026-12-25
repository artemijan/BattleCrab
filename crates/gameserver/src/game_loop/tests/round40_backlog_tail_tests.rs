//! Round 40 backlog, AI/cast tail
//! (`parity-audit-2026-12-24-round40-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use crate::model::PlayerIntent;
use crate::model::components::combat::{
    AiTarget, AttackState, CastTargetLastSeen, Casting, Immobilized, Intent,
};
use crate::model::components::skills::SkillBook;
use crate::model::skill::Skill;
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use crate::model::stats::{Stat, StatModifierType};
use crate::network::server_packets::opcodes;

const CASTER: i32 = 4001;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

/// A rooted caster's CAST on an out-of-range monster: the walk waits, with
/// no follow, so the cast target never becomes the AI target.
fn rooted_cast_at(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, npc_oid: i32) {
    spawn_targeted_monster(world, rx, npc_oid, 700);
    world.objects.add_components(&CASTER, Immobilized);
    handle_request_magic_skill_use(world, 1, &magic_skill_use_body(1177, false));
    assert!(matches!(
        world.objects.get_component::<Intent>(&CASTER),
        Some(Intent(PlayerIntent::Cast { target_object_id, .. })) if *target_object_id == npc_oid
    ));
    assert!(!crate::game_loop::space::position::is_moving(world, CASTER));
    drain(rx);
}

/// `AbstractAI._target` outlives the intention that set it: the monster an
/// earlier attack aimed at is still the AI target under a CAST that waits
/// (rooted), so its leaving the world runs `onActionForgetObject`'s
/// `setIntention(ACTIVE)` — the CAST ends — and `setTarget(null)`.
#[test]
fn a_stale_ai_target_leaving_the_world_ends_a_waiting_cast() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let old_oid = NPC_OID + 4_001;
    let cast_oid = NPC_OID + 4_002;
    spawn_targeted_monster(&mut world, &mut rx, old_oid, 200);
    // The attack on it ended (IDLE) and left it as the AI's `_target`.
    world.objects.add_components(&CASTER, AiTarget(old_oid));
    rooted_cast_at(&mut world, &mut rx, cast_oid);
    assert_eq!(
        crate::game_loop::combat::ai_target(&world, CASTER),
        Some(old_oid)
    );

    crate::game_loop::npc::despawn_npc_by_oid(&mut world, old_oid);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<AiTarget>(&CASTER));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 0);
}

/// A CAST target that leaves the world while the walk to it is not
/// following it (the caster rooted) is kept at its last coordinates: once
/// free the caster walks there, and the arrival's `doCast` refuses it
/// (`ActionFailed`, IDLE).
#[test]
fn a_rooted_cast_s_gone_target_is_walked_to_once_free_then_refused() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_003;
    rooted_cast_at(&mut world, &mut rx, npc_oid);

    crate::game_loop::npc::despawn_npc_by_oid(&mut world, npc_oid);

    // The CAST stands, with the target's last spot.
    assert!(matches!(
        world.objects.get_component::<Intent>(&CASTER),
        Some(Intent(PlayerIntent::Cast { .. }))
    ));
    assert!(
        world
            .objects
            .get_component::<CastTargetLastSeen>(&CASTER)
            .is_some_and(|s| s.target_object_id == npc_oid && s.x == 700)
    );
    combat::player_cast_think(&mut world, CASTER);
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 0);
    assert!(world.objects.has_component::<Intent>(&CASTER));

    // Freed: the walk goes to the old spot.
    world.objects.remove_component::<Immobilized>(&CASTER);
    combat::player_cast_think(&mut world, CASTER);
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));
    assert!(world.objects.has_component::<Intent>(&CASTER));

    // Arrived in range of it: `doCast` refuses the gone target.
    crate::game_loop::space::position::stop_movement(&mut world, CASTER);
    world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&CASTER)
        .unwrap()
        .x = 690;
    drain(&mut rx);
    combat::player_cast_think(&mut world, CASTER);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    assert!(!world.objects.has_component::<CastTargetLastSeen>(&CASTER));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
}

/// `triggerCast`'s reuse for a toggle: `disableSkill(skill,
/// skill.getReuseDelay())` — the raw delay, a lock with no time stamp.
#[test]
fn a_toggle_s_reuse_is_the_raw_delay_with_no_time_stamp() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let skill = Skill {
        id: 9401,
        level: 1,
        name: "Toggle 9401".into(),
        operate_type: OperateType::Toggle,
        target_type: TargetType::None_,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        magic_type: 1,
        abnormal_level: 1,
        abnormal_type: "TOGGLE9401".into(),
        activate_rate: -1,
        reuse_delay: 5_000,
        reuse_delay_group: -1,
        can_be_dispelled: true,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalDefence,
            mode: StatModifierType::Per,
            amount: 10.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(9401, 1);
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9401, false, false);

    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, CASTER, 9401
    ));
    assert!(!crate::game_loop::skills::cast::has_skill_reuse(
        &world, CASTER, &skill
    ));
    assert!(crate::game_loop::skills::cast::is_reuse_locked(
        &world, CASTER, &skill
    ));
    advance_ticks(&mut world, 50);
    assert!(!crate::game_loop::skills::cast::is_reuse_locked(
        &world, CASTER, &skill
    ));
}

/// `CreatureAI.onIntentionCast`: a CAST set while a swing runs (the
/// `nextAction CAST` re-entry) waits for the swing's end — `CastTask` —
/// then casts.
#[test]
fn a_cast_intention_set_mid_swing_waits_for_the_swing_to_end() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_004;
    // 15484 (Lightning, `nextAction CAST`) is in the real skill table only.
    world.data.skill_data = crate::data::dist::skills_owned();
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 300);
    let end = world.tick + 5;
    world.objects.add_components(
        &CASTER,
        AttackState {
            attack_end_tick: end,
            ..Default::default()
        },
    );

    crate::game_loop::skills::cast::resume_action_after_cast_for_test(
        &mut world, CASTER, npc_oid, 15484, 1, 0, false,
    );

    assert!(!world.objects.has_component::<Casting>(&CASTER));
    advance_ticks(&mut world, 4);
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    advance_ticks(&mut world, 1);
    assert!(
        world
            .objects
            .get_component::<Casting>(&CASTER)
            .is_some_and(|c| c.0.skill_id == 15484)
    );
}
