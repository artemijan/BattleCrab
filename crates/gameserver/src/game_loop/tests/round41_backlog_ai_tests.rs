//! Round 41 backlog, AI target tail
//! (`parity-audit-2026-12-24-round41-backlog-ai.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use data::model::PlayerIntent;
use data::model::ShotType;
use data::model::components::combat::{
    AiTarget, CastTargetLastSeen, Casting, Immobilized, Intent, MoveToIntent,
};
use data::model::components::skills::SkillBook;
use data::model::components::space::{Following, MoveToPawnState, Position};
use data::model::skill::Skill;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use data::model::stats::{Stat, StatModifierType};
use network::server_packets::opcodes;

const CASTER: i32 = 4101;
const OTHER: i32 = 4102;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

fn set_x(world: &mut World, oid: i32, x: i32) {
    world.objects.get_component_mut::<Position>(&oid).unwrap().x = x;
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
    crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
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
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));

    // The walk ended outside the strict reach but inside the band.
    let cast_range = world.data.skill_data.get(1177, 1).unwrap().cast_range;
    let target_radius = world
        .objects
        .get_component::<CastTargetLastSeen>(&CASTER)
        .unwrap()
        .collision_radius;
    let own_radius = combat::combatant(&world, CASTER).unwrap().collision_radius;
    let reach = f64::from(cast_range) + own_radius + target_radius;
    crate::game_loop::space::position::stop_movement(&mut world, CASTER);
    set_x(&mut world, CASTER, 700 - (reach + 50.0).ceil() as i32);
    drain(&mut rx);
    combat::player_cast_think(&mut world, CASTER);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<Following>(&CASTER));
    assert!(!world.objects.has_component::<Casting>(&CASTER));
    assert!(!crate::game_loop::space::position::is_moving(
        &world, CASTER
    ));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
}

/// `CreatureFollowTaskManager.follow`: the gone target's last spot more than
/// 3000 away gives the walk up — `setIntention(IDLE)`, no `ActionFailed`.
#[test]
fn a_gone_cast_target_past_3000_is_given_up() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_102;
    freed_cast_at_gone_target(&mut world, &mut rx, npc_oid);
    set_x(&mut world, CASTER, 700 - 3_100);

    combat::player_cast_think(&mut world, CASTER);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!world.objects.has_component::<CastTargetLastSeen>(&CASTER));
    assert!(!world.objects.has_component::<Following>(&CASTER));
    assert!(!crate::game_loop::space::position::is_moving(
        &world, CASTER
    ));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 0);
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

    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));
    assert_eq!(count(&drain(&mut rx), opcodes::MOVE_TO_PAWN), 1);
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

    crate::game_loop::space::visibility::on_leave_world(&mut world, OTHER);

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

/// `onActionForgetObject` keeps a MOVE_TO intention: the ordered walk goes
/// on when the AI target leaves the world.
#[test]
fn an_ordered_walk_survives_the_ai_target_s_forget() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_104;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 200);
    world.objects.add_components(&CASTER, AiTarget(npc_oid));
    let cur = *world.objects.get_component::<Position>(&CASTER).unwrap();
    crate::game_loop::space::position::move_to::intention_move_to(
        &mut world,
        1,
        CASTER,
        cur,
        (-500, 0, 0),
    );
    assert!(world.objects.has_component::<MoveToIntent>(&CASTER));

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);

    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));
    assert!(world.objects.has_component::<MoveToIntent>(&CASTER));
    assert!(!world.objects.has_component::<AiTarget>(&CASTER));
}

/// A move no intention ordered (here a bare `moveToLocation`) runs under
/// IDLE: the forget's `setIntention(ACTIVE)` stops it.
#[test]
fn a_walk_under_idle_is_stopped_by_the_ai_target_s_forget() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_105;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 200);
    world.objects.add_components(&CASTER, AiTarget(npc_oid));
    let cur = *world.objects.get_component::<Position>(&CASTER).unwrap();
    crate::game_loop::space::position::move_to::start_move(
        &mut world,
        1,
        CASTER,
        cur,
        (-500, 0, 0),
        None,
    );
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);

    assert!(!crate::game_loop::space::position::is_moving(
        &world, CASTER
    ));
    assert!(!world.objects.has_component::<AiTarget>(&CASTER));
}

/// A new intention ends MOVE_TO: an attack set over a walk, then dropped,
/// does not bring the walk's MOVE_TO back.
#[test]
fn another_intention_ends_move_to() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_106;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 600);
    let cur = *world.objects.get_component::<Position>(&CASTER).unwrap();
    crate::game_loop::space::position::move_to::intention_move_to(
        &mut world,
        1,
        CASTER,
        cur,
        (-500, 0, 0),
    );
    assert!(crate::game_loop::space::position::move_to::is_move_to_intention(&world, CASTER));

    combat::resume_attack_intent(&mut world, CASTER, npc_oid);
    assert!(!world.objects.has_component::<MoveToIntent>(&CASTER));
    world.objects.remove_component::<Intent>(&CASTER);

    assert!(!crate::game_loop::space::position::move_to::is_move_to_intention(&world, CASTER));
}

/// A toggle goes through `triggerCast` whole: `activateSkill`'s tail spends
/// the charged spiritshot of a magic toggle.
#[test]
fn a_toggle_runs_trigger_cast_s_activate_skill() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let skill = Skill {
        id: 9411,
        level: 1,
        name: "Toggle 9411".into(),
        operate_type: OperateType::Toggle,
        target_type: TargetType::Self_,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        magic_type: 1,
        abnormal_level: 1,
        abnormal_type: "TOGGLE9411".into(),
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
    };
    world.data.skill_data.insert_for_test(skill);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(9411, 1);
    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .charge_shot(ShotType::Spiritshots);
    drain(&mut rx);

    use_magic(&mut world, 1, CASTER, 9411, false, false);

    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, CASTER, 9411
    ));
    assert!(
        !world
            .objects
            .get_component::<Player>(&CASTER)
            .unwrap()
            .is_charged_shot(ShotType::Spiritshots)
    );
}
