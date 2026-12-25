//! Round 39 backlog, cast tail
//! (`parity-audit-2026-12-24-round39-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use crate::model::PlayerIntent;
use crate::model::components::combat::{AttackState, Casting, Intent, QueuedAction};
use crate::model::components::skills::SkillBook;
use crate::model::skill::Skill;
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use crate::model::stats::{Stat, StatModifierType};
use crate::network::server_packets::opcodes;

const CASTER: i32 = 3901;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

fn toggle(id: i32) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("Toggle {id}"),
        operate_type: OperateType::Toggle,
        target_type: TargetType::None_,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        magic_type: 1,
        abnormal_level: 1,
        abnormal_type: format!("TOGGLE{id}"),
        activate_rate: -1,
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
    }
}

fn learn(world: &mut World, skill: Skill) {
    let id = skill.id;
    world.data.skill_data.insert_for_test(skill);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(id, 1);
}

/// `useMagic`'s queue holds a toggle too: clicked mid-swing it is parked in
/// the queue slot, not switched on.
#[test]
fn a_toggle_clicked_mid_swing_is_queued() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    learn(&mut world, toggle(9390));
    world.objects.add_components(
        &CASTER,
        AttackState {
            attack_end_tick: world.tick + 5,
            ..Default::default()
        },
    );
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9390, false, false);

    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, CASTER, 9390
    ));
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&CASTER),
        Some(QueuedAction::Skill { skill_id: 9390, .. })
    ));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
}

/// A toggle goes through `doCast` → `checkUseConditions`: short of its
/// `mpInitialConsume` it is refused with `NOT_ENOUGH_MP` and the two
/// `ActionFailed`s (`checkUseConditions`' and `doCast`'s).
#[test]
fn a_toggle_short_of_mp_is_refused_by_cast_skill() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mut skill = toggle(9391);
    skill.mp_initial_consume = 1_000;
    learn(&mut world, skill);
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9391, false, false);

    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, CASTER, 9391
    ));
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, server_packets::sm_ids::NOT_ENOUGH_MP));
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 2);
}

/// A toggle that goes on sends no `ActionFailed` (`triggerCast` sends none)
/// and, being a good skill, leaves the interrupted attack to resume.
#[test]
fn a_toggle_switched_on_keeps_the_attack_and_sends_no_action_failed() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    learn(&mut world, toggle(9392));
    let npc_oid = NPC_OID + 3_901;
    world.objects.add_components(
        &CASTER,
        Intent(PlayerIntent::Attack {
            target_object_id: npc_oid,
        }),
    );
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9392, false, false);

    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, CASTER, 9392
    ));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    let pkts = drain(&mut rx);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 0);
    assert_eq!(count(&pkts, opcodes::MAGIC_SKILL_USE), 1);
    assert!(matches!(
        world.objects.get_component::<Intent>(&CASTER),
        Some(Intent(PlayerIntent::Attack { target_object_id })) if *target_object_id == npc_oid
    ));
}

/// The walk to a creature cast target follows it, and `startFollow` makes it
/// the AI's target: when it leaves the world `onActionForgetObject` stops the
/// caster and sets IDLE at once — no walk to the old spot, no `ActionFailed`.
#[test]
fn a_followed_cast_target_leaving_the_world_ends_the_cast_at_once() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 3_902;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));
    assert!(
        world
            .objects
            .get_component::<crate::model::components::space::Following>(&CASTER)
            .is_some_and(|f| f.target_object_id == npc_oid)
    );
    drain(&mut rx);

    crate::game_loop::npc::despawn_npc_by_oid(&mut world, npc_oid);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!crate::game_loop::space::position::is_moving(
        &world, CASTER
    ));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 0);
}

/// `checkUseConditions`' event leg: a player on an event may not use a
/// teleport skill, told so in free text, then `doCast`'s `ActionFailed`.
#[test]
fn a_teleport_skill_is_refused_on_an_event() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    learn(
        &mut world,
        Skill {
            id: 9393,
            level: 1,
            name: "Escape Test".into(),
            operate_type: OperateType::Active,
            target_type: TargetType::Self_,
            affect_scope: AffectScope::Single,
            affect_object: AffectObject::All,
            magic_type: 1,
            hit_time: 1_000,
            reuse_delay_group: -1,
            effects: vec![SkillEffect::Teleport {
                x: 100,
                y: 100,
                z: 0,
            }],
            ..Default::default()
        },
    );
    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .on_event = true;
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9393, false, false);

    assert!(!world.objects.has_component::<Casting>(&CASTER));
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, server_packets::sm_ids::S1_2));
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);

    // Off the event the same skill casts.
    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .on_event = false;
    use_magic(&mut world, 1, CASTER, 9393, false, false);
    assert!(world.objects.has_component::<Casting>(&CASTER));
}

/// `stopCasting`'s `nextAction CAST` recasts the finished cast's own
/// instance: its enchant sub-level, not the player's current enchant.
#[test]
fn a_next_action_cast_keeps_the_cast_s_sub_level() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 3_903;
    // 15484 (Lightning, `nextAction CAST`) is in the real skill table only.
    world.data.skill_data = crate::data::dist::skills_owned();
    let mut enchanted = world.data.skill_data.get(15484, 1).unwrap().clone();
    enchanted.sub_level = 1001;
    world.data.skill_data.insert_enchanted_for_test(enchanted);
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 300);

    crate::game_loop::skills::cast::resume_action_after_cast_for_test(
        &mut world, CASTER, npc_oid, 15484, 1, 1001, false,
    );

    assert!(
        world
            .objects
            .get_component::<Casting>(&CASTER)
            .is_some_and(|c| c.0.skill_id == 15484 && c.0.skill_sub_level == 1001)
    );
}
