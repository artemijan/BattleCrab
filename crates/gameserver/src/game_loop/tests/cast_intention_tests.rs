//! A player's cast from the click to the launch: the walk into range, what
//! `doCast` refuses, toggles, the `nextAction` recast, and the cast target
//! that leaves. Deterministic: no roll is drawn, no wall clock is read by what
//! is asserted.

use super::*;
use crate::game_loop::npc::death::despawn_npc_by_oid;
use crate::game_loop::skills::{abnormal, cast};
use crate::game_loop::space::position;
use data::model::components::combat::{
    AiTarget, AttackState, CastTargetLastSeen, Casting, Immobilized, Intent, QueuedAction,
};
use data::model::components::skills::SkillBook;
use data::model::components::space::{Following, MoveToPawnState, Movement, PathWait};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use data::model::stats::{Stat, StatModifierType};
use data::model::{PlayerIntent, ShotType};
use network::server_packets::opcodes;

const CASTER: i32 = 3901;
const OTHER: i32 = 3902;
/// Lightning, `nextAction CAST`; in the real skill table only.
const LIGHTNING: i32 = 15484;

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
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalDefence,
            StatModifierType::Per,
            10.0,
        ))],
        ..Default::default()
    }
}

fn learn(world: &mut World, skill: Skill) {
    let id = skill.id;
    world.data.skill_data.insert_for_test(skill);
    world.comp_mut::<SkillBook>(CASTER).0.insert(id, 1);
}

/// Puts the walking caster at `x` with the walk over, as if it had arrived,
/// and runs the cast think there.
fn arrive_and_think(world: &mut World, oid: i32, x: i32) {
    world.objects.remove_component::<Movement>(&oid);
    world.objects.remove_component::<PathWait>(&oid);
    world.position_mut(oid).x = x;
    combat::player_cast_think(world, oid);
}

fn put_on_reuse(world: &mut World, oid: i32, skill_id: i32, level: i32) {
    let skill = world.data.skill_data.get(skill_id, level).unwrap().clone();
    cast::add_time_stamp(world, oid, &skill, 30_000);
}

fn casting_at(world: &World, oid: i32, skill_id: i32, target: i32) -> bool {
    world
        .objects
        .get_component::<Casting>(&oid)
        .is_some_and(|c| c.0.skill_id == skill_id && c.0.target_object_id == target)
}

// --- The walk into range, then `doCast` ----------------------------------------

/// `castSkill`'s checks run in `doCast`, after the walk: a far cast short of
/// MP walks first and is refused on arrival, then goes IDLE.
#[test]
fn a_far_cast_short_of_mp_walks_before_the_refusal() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_701;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);
    world.vitals_mut(3001).cur_mp = 0.0;

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0, "no refusal yet");
    assert!(world.objects.has_component::<Intent>(&3001), "walks first");

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::NOT_ENOUGH_MP]
    );
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// A cast target that dies on the way is walked to; the arrival's `doCast`
/// target handler (`sendMessage == false`) refuses it with a bare
/// `ActionFailed` and IDLE.
#[test]
fn a_cast_target_dead_on_arrival_fails_silently() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_702;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    world.vitals_mut(npc_oid).dead = true;
    combat::player_cast_think(&mut world, 3001);
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "a dead target is walked to"
    );
    drain(&mut a_rx);

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// The walk's arrival is `doCast`, not `useMagic`: a skill that went on
/// reuse on the way is refused by `checkUseConditions`' `isSkillDisabled`
/// with a bare `ActionFailed` (and `doCast`'s own), not `useMagic`'s
/// remaining-time message.
#[test]
fn the_cast_arrival_refuses_a_reuse_without_use_magic_s_message() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_801;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(world.objects.has_component::<Intent>(&3001), "walks first");
    let level = cast::known_skill_level(&world, 3001, 1177).unwrap();
    put_on_reuse(&mut world, 3001, 1177, level);
    drain(&mut a_rx);

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0, "no reuse message");
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 2);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// A cast refused inside `SkillCaster.castSkill` (here for MP) is `doCast`'s
/// failed cast: `checkUseConditions`' `ActionFailed`, `doCast`'s own, and
/// `setIntention(ACTIVE)` — the follow it interrupted is over.
#[test]
fn a_cast_refused_for_mp_goes_idle() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    world.objects.add_components(
        &3001,
        Following {
            target_object_id: 3002,
            offset: 0,
        },
    );
    world.objects.add_components(
        &3001,
        Intent(PlayerIntent::Follow {
            target_object_id: 3002,
        }),
    );
    world.vitals_mut(3001).cur_mp = 0.0;
    drain(&mut a_rx);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));

    let pkts = drain(&mut a_rx);
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::NOT_ENOUGH_MP]
    );
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 2);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Following>(&3001));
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
    world.player_mut(CASTER).on_event = true;
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9393, false, false);

    assert!(!world.objects.has_component::<Casting>(&CASTER));
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, server_packets::sm_ids::S1_2));
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);

    // Off the event the same skill casts.
    world.player_mut(CASTER).on_event = false;
    use_magic(&mut world, 1, CASTER, 9393, false, false);
    assert!(world.objects.has_component::<Casting>(&CASTER));
}

// --- `nextAction CAST` ----------------------------------------------------------

/// `stopCasting`'s `nextAction CAST` sets the CAST intention with the cast's
/// own skill and no `useMagic`: a skill the player never learned (a stance
/// variant is one) is cast again, at the finished cast's enchant sub-level, not
/// the player's current enchant.
#[test]
fn a_next_action_cast_recasts_the_same_skill_without_use_magic() {
    for (label, sub_level) in [("plain", 0), ("enchanted", 1001)] {
        let (mut world, _db, _l) = combat_test_world();
        let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
        let npc_oid = NPC_OID + 3_802;
        world.data.skill_data = data::dist::skills_owned();
        if sub_level > 0 {
            let mut enchanted = world.data.skill_data.get(LIGHTNING, 1).unwrap().clone();
            enchanted.sub_level = sub_level;
            world.data.skill_data.insert_enchanted_for_test(enchanted);
        }
        spawn_targeted_monster(&mut world, &mut rx, npc_oid, 300);
        assert!(cast::known_skill_level(&world, CASTER, LIGHTNING).is_none());

        cast::resume_action_after_cast_for_test(
            &mut world, CASTER, npc_oid, LIGHTNING, 1, sub_level, false,
        );

        assert!(casting_at(&world, CASTER, LIGHTNING, npc_oid), "{label}");
        assert_eq!(
            world.comp::<Casting>(CASTER).0.skill_sub_level,
            sub_level,
            "{label}: the sub-level"
        );
    }
}

/// The `nextAction CAST` re-entry out of range walks with the cast's skill
/// held in the intention, and the arrival's `doCast` casts it.
#[test]
fn a_next_action_cast_out_of_range_walks_then_casts() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_803;
    world.data.skill_data = data::dist::skills_owned();
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 1_200);

    cast::resume_action_after_cast_for_test(&mut world, 3001, npc_oid, LIGHTNING, 1, 0, false);
    assert!(matches!(
        world.objects.get_component::<Intent>(&3001),
        Some(Intent(PlayerIntent::Cast {
            skill_id: LIGHTNING,
            skill_level: 1,
            ..
        }))
    ));

    arrive_and_think(&mut world, 3001, 700);

    assert!(casting_at(&world, 3001, LIGHTNING, npc_oid));
}

/// `CreatureAI.onIntentionCast`: a CAST set while a swing runs (the
/// `nextAction CAST` re-entry) waits for the swing's end — `CastTask` —
/// then casts.
#[test]
fn a_cast_intention_set_mid_swing_waits_for_the_swing_to_end() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_004;
    world.data.skill_data = data::dist::skills_owned();
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 300);
    let end = world.tick + 5;
    world.objects.add_components(
        &CASTER,
        AttackState {
            attack_end_tick: end,
            ..Default::default()
        },
    );

    cast::resume_action_after_cast_for_test(&mut world, CASTER, npc_oid, LIGHTNING, 1, 0, false);

    assert!(!world.objects.has_component::<Casting>(&CASTER));
    advance_ticks(&mut world, 4);
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    advance_ticks(&mut world, 1);
    assert!(casting_at(&world, CASTER, LIGHTNING, npc_oid));
}

// --- Toggles ---------------------------------------------------------------------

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

    assert!(!abnormal::has_buff(&world, CASTER, 9390));
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&CASTER),
        Some(QueuedAction::Skill { skill_id: 9390, .. })
    ));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);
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

    assert!(!abnormal::has_buff(&world, CASTER, 9391));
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

    assert!(abnormal::has_buff(&world, CASTER, 9392));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    let pkts = drain(&mut rx);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 0);
    assert_eq!(count(&pkts, opcodes::MAGIC_SKILL_USE), 1);
    assert!(matches!(
        world.objects.get_component::<Intent>(&CASTER),
        Some(Intent(PlayerIntent::Attack { target_object_id })) if *target_object_id == npc_oid
    ));
}

/// `triggerCast`'s reuse for a toggle: `disableSkill(skill,
/// skill.getReuseDelay())` — the raw delay, a lock with no time stamp.
#[test]
fn a_toggle_s_reuse_is_the_raw_delay_with_no_time_stamp() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let skill = Skill {
        reuse_delay: 5_000,
        ..toggle(9401)
    };
    learn(&mut world, skill.clone());
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9401, false, false);

    assert!(abnormal::has_buff(&world, CASTER, 9401));
    assert!(!cast::has_skill_reuse(&world, CASTER, &skill));
    assert!(cast::is_reuse_locked(&world, CASTER, &skill));
    advance_ticks(&mut world, 50);
    assert!(!cast::is_reuse_locked(&world, CASTER, &skill));
}

/// A toggle goes through `triggerCast` whole: `activateSkill`'s tail spends
/// the charged spiritshot of a magic toggle.
#[test]
fn a_toggle_runs_trigger_cast_s_activate_skill() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let skill = Skill {
        target_type: TargetType::Self_,
        ..toggle(9411)
    };
    learn(&mut world, skill);
    world.player_mut(CASTER).charge_shot(ShotType::Spiritshots);
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9411, false, false);

    assert!(abnormal::has_buff(&world, CASTER, 9411));
    assert!(!world.player(CASTER).is_charged_shot(ShotType::Spiritshots));
}

// --- The cast target leaves ------------------------------------------------------

/// `onActionForgetObject`'s `abortCast(sc -> sc.getTarget() == object)`: the
/// cast target leaving sight aborts the cast of a caster with nothing selected
/// (`canAbortCast`). With the target still selected Java notifies the AI before
/// its `setTarget(null)`, so `canAbortCast` fails and the cast goes on.
#[test]
fn a_forgotten_cast_target_aborts_only_an_unselected_cast() {
    for (label, selected) in [("nothing selected", false), ("still selected", true)] {
        let (mut world, ..) = cast_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
        handle_action(&mut world, 1, &action_body(3002, 0));
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
        assert!(world.objects.has_component::<Casting>(&3001), "{label}");
        if !selected {
            combat::target::drop_target_notify(&mut world, 3001);
        }
        drain(&mut a_rx);

        visibility::on_leave_world(&mut world, 3002);

        assert_eq!(
            world.objects.has_component::<Casting>(&3001),
            selected,
            "{label}: the cast"
        );
        assert_eq!(
            drain_count(&mut a_rx, opcodes::MAGIC_SKILL_CANCELED),
            usize::from(!selected),
            "{label}: an abort stops the animation"
        );
    }
}

/// A teleport's `setTarget(null)` runs before `decayMe`, whose forget at the
/// leaver's own AI then aborts a cast aimed at anything it saw, even though
/// `teleToLocation`'s own `abortCast()` found the target still selected.
#[test]
fn a_teleport_aborts_a_cast_at_a_selected_target() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    assert!(world.objects.has_component::<Casting>(&3001));
    drain(&mut a_rx);

    combat::death::restart::teleport_player(&mut world, 3001, 5_000, 5_000, 0);

    assert!(!world.objects.has_component::<Casting>(&3001));
    assert_eq!(drain_count(&mut a_rx, opcodes::MAGIC_SKILL_CANCELED), 1);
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
    assert!(position::is_moving(&world, CASTER));
    assert!(
        world
            .objects
            .get_component::<Following>(&CASTER)
            .is_some_and(|f| f.target_object_id == npc_oid)
    );
    drain(&mut rx);

    despawn_npc_by_oid(&mut world, npc_oid);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!position::is_moving(&world, CASTER));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 0);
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
    assert!(!position::is_moving(world, CASTER));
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
    assert_eq!(combat::ai_target(&world, CASTER), Some(old_oid));

    despawn_npc_by_oid(&mut world, old_oid);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<AiTarget>(&CASTER));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 0);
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

    despawn_npc_by_oid(&mut world, npc_oid);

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
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 0);
    assert!(world.objects.has_component::<Intent>(&CASTER));

    // Freed: the walk goes to the old spot.
    world.objects.remove_component::<Immobilized>(&CASTER);
    combat::player_cast_think(&mut world, CASTER);
    assert!(position::is_moving(&world, CASTER));
    assert!(world.objects.has_component::<Intent>(&CASTER));

    // Arrived in range of it: `doCast` refuses the gone target.
    position::stop_movement(&mut world, CASTER);
    world.position_mut(CASTER).x = 690;
    drain(&mut rx);
    combat::player_cast_think(&mut world, CASTER);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    assert!(!world.objects.has_component::<CastTargetLastSeen>(&CASTER));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);
}

/// A rooted caster's Wind Strike on a monster at `x = 700`, which then
/// leaves the world: the CAST stands with the target's last spot. The
/// caster is freed.
fn freed_cast_at_gone_target(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
) {
    spawn_targeted_monster(world, rx, npc_oid, 700);
    world.objects.add_components(&CASTER, Immobilized);
    handle_request_magic_skill_use(world, 1, &magic_skill_use_body(1177, false));
    despawn_npc_by_oid(world, npc_oid);
    assert!(
        world
            .objects
            .get_component::<CastTargetLastSeen>(&CASTER)
            .is_some_and(|s| s.target_object_id == npc_oid && s.x == 700)
    );
    world.objects.remove_component::<Immobilized>(&CASTER);
    drain(rx);
}

/// `maybeMoveToPawn` → `startFollow` for the gone target too: the walk to
/// its last spot is a follow, so the think engages anywhere inside the
/// follow's +100 band — and `doCast` refuses the gone target there.
#[test]
fn the_walk_to_a_gone_cast_target_is_a_follow_with_the_wider_band() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_101;
    freed_cast_at_gone_target(&mut world, &mut rx, npc_oid);

    combat::player_cast_think(&mut world, CASTER);
    assert!(
        world
            .objects
            .get_component::<Following>(&CASTER)
            .is_some_and(|f| f.target_object_id == npc_oid)
    );
    assert!(position::is_moving(&world, CASTER));

    // The walk ended outside the strict reach but inside the band.
    let cast_range = world.data.skill_data.get(1177, 1).unwrap().cast_range;
    let target_radius = world.comp::<CastTargetLastSeen>(CASTER).collision_radius;
    let own_radius = combat::combatant(&world, CASTER).unwrap().collision_radius;
    let reach = f64::from(cast_range) + own_radius + target_radius;
    position::stop_movement(&mut world, CASTER);
    world.position_mut(CASTER).x = 700 - (reach + 50.0).ceil() as i32;
    drain(&mut rx);
    combat::player_cast_think(&mut world, CASTER);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<Following>(&CASTER));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    assert!(!position::is_moving(&world, CASTER));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);
}

/// `CreatureFollowTaskManager.follow`: the gone target's last spot more than
/// 3000 away gives the walk up — `setIntention(IDLE)`, no `ActionFailed`.
#[test]
fn a_gone_cast_target_past_3000_is_given_up() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_102;
    freed_cast_at_gone_target(&mut world, &mut rx, npc_oid);
    world.position_mut(CASTER).x = 700 - 3_100;

    combat::player_cast_think(&mut world, CASTER);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<CastTargetLastSeen>(&CASTER));
    assert!(!world.objects.has_component::<Following>(&CASTER));
    assert!(!position::is_moving(&world, CASTER));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 0);
}

/// The path worker's answer for a leg toward the gone target is walked, not
/// dropped: the target is read at its last spot.
#[test]
fn a_path_reply_for_a_gone_cast_target_is_walked() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_103;
    freed_cast_at_gone_target(&mut world, &mut rx, npc_oid);
    world.objects.add_components(
        &CASTER,
        MoveToPawnState {
            target_object_id: npc_oid,
            offset: 100,
            timeout_tick: world.tick + 10,
        },
    );

    assert!(combat::take_chase_path_reply(
        &mut world,
        CASTER,
        (600, 0, 0),
        false
    ));

    assert!(position::is_moving(&world, CASTER));
    assert_eq!(drain_count(&mut rx, opcodes::MOVE_TO_PAWN), 1);
}

/// `decayMe` notifies only the surrounding regions: a caster out of view
/// keeps its CAST, and the target's `_castTarget` coordinates are where it
/// logged out, not where it left the caster's sight.
#[test]
fn a_cast_target_logging_out_out_of_view_is_kept_at_its_final_spot() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let _other_rx = ingame_caster(&mut world, 2, OTHER, 40_000, 0);
    world.objects.add_components(
        &CASTER,
        Intent(PlayerIntent::Cast {
            skill_id: 1177,
            skill_level: 1,
            skill_sub_level: 0,
            ctrl: false,
            shift: false,
            target_object_id: OTHER,
        }),
    );
    // Where it was when it left the caster's sight.
    world.objects.add_components(
        &CASTER,
        CastTargetLastSeen {
            target_object_id: OTHER,
            x: 3_000,
            y: 0,
            z: 0,
            collision_radius: 8.0,
        },
    );
    drain(&mut rx);

    visibility::on_leave_world(&mut world, OTHER);

    assert!(matches!(
        world.objects.get_component::<Intent>(&CASTER),
        Some(Intent(PlayerIntent::Cast { target_object_id, .. })) if *target_object_id == OTHER
    ));
    assert!(
        world
            .objects
            .get_component::<CastTargetLastSeen>(&CASTER)
            .is_some_and(|s| s.target_object_id == OTHER && s.x == 40_000)
    );
}
