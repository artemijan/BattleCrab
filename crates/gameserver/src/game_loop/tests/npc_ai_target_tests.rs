//! Whom an NPC's AI holds as its target: what clears it, the walk home it
//! stops, the cast it lets go, the idle buffs it is turned to, and whether a
//! guard may attack it. Deterministic: every draw has a single candidate, and no
//! wall clock is read.

use super::*;
use data::model::npc::{NpcAi, NpcIntention};
use data::model::skill::Skill;
use data::model::skill::target::TargetType;
use data::npc_ai_skills::NpcAiSkillIndex;

const ME: i32 = 4801;
const GUARD_ID: i32 = 41_800;
const MOB_ID: i32 = 41_801;
const GUARD_OID: i32 = NPC_OID + 4_800;
const GUARD2_OID: i32 = NPC_OID + 4_801;
const MOB: i32 = NPC_OID + 4_802;
const MATE: i32 = NPC_OID + 4_803;
const BUFF_A: i32 = 49_001;
const BUFF_B: i32 = 49_002;

fn ai_of(world: &World, npc: i32) -> NpcAi {
    *world.comp::<NpcAi>(npc)
}

fn aim(world: &mut World, npc: i32, target: i32) {
    world.comp_mut::<NpcAi>(npc).target = target;
}

/// A monster spawned at x 100 whose AI target is the player, dragged to
/// x 900, past `MaxDriftRange`.
fn drifted_world() -> World {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    world.position_mut(MOB).x = 900;
    aim(&mut world, MOB, ME);
    world
}

/// `thinkActive`'s walk home skips a mob whose AI target is a living,
/// visible creature; a hidden target, one no longer in the world, or none,
/// sends it home.
#[test]
fn a_living_visible_target_keeps_a_drifted_mob_from_walking_home() {
    for (case, target, hidden, home) in [
        ("living target", ME, false, false),
        ("hidden target", ME, true, true),
        ("no target", 0, false, true),
        ("a target gone from the world", NPC_OID + 4_899, false, true),
    ] {
        let mut world = drifted_world();
        aim(&mut world, MOB, target);
        if hidden {
            world.objects.add_components(
                &ME,
                data::model::components::player::AdminFlags {
                    hidden: true,
                    ..Default::default()
                },
            );
        }
        ai::npc_ai_tick(&mut world);
        assert_eq!(
            ai_of(&world, MOB).intention == NpcIntention::MoveTo,
            home,
            "{case}"
        );
    }
}

/// The forget compares against the AI target, not the most hated: a mob
/// hating a player it never turned on keeps the grudge when the player
/// leaves its block.
#[test]
fn a_hated_player_who_is_not_the_target_is_no_forget() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    add_hate(&mut world, MOB, ME, 100.0, 0.0);
    world.position_mut(ME).x = 3 * 2048 + 100;
    visibility::update_region(&mut world, ME);
    assert_eq!(hate_on(&world, MOB, ME), 100.0);
    assert_ne!(ai_of(&world, MOB).global_aggro, -25);
}

/// `switchRegion` with the NPC as the mover: a mob that walks out of its
/// target's block forgets it (`Attackable.setTarget(null)`: entry removed,
/// −25 calm on the emptied list).
#[test]
fn a_mob_walking_out_of_its_targets_block_forgets_it() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    add_hate(&mut world, MOB, ME, 100.0, 0.0);
    aim(&mut world, MOB, ME);
    world.position_mut(MOB).x = 3 * 2048 + 100;
    visibility::update_npc_region(&mut world, MOB);
    let ai = ai_of(&world, MOB);
    assert_eq!(ai.target, 0);
    assert_eq!(ai.global_aggro, -25);
    assert_eq!(hate_on(&world, MOB, ME), 0.0);
}

/// A guard whose target is a monster that leaves the world (its corpse
/// decays) lets go of it (`removeVisibleObject` at the NPCs' AIs).
#[test]
fn a_despawned_target_is_forgotten_by_the_npc_holding_it() {
    let (mut world, ..) = combat_test_world();
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 200, 0, 0);
    add_hate(&mut world, GUARD_OID, MOB, 50.0, 0.0);
    aim(&mut world, GUARD_OID, MOB);
    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, MOB);
    let ai = ai_of(&world, GUARD_OID);
    assert_eq!(ai.target, 0);
    assert_eq!(ai.global_aggro, -25);
}

/// `Creature.teleToLocation`'s own `setTarget(null)`: the teleported mob
/// lets go of its target, and with the list emptied stands down.
#[test]
fn a_teleported_mob_drops_its_target_and_calms() {
    let mut world = drifted_world();
    add_hate(&mut world, MOB, ME, 100.0, 0.0);
    crate::game_loop::npc::relocate_npc(&mut world, MOB, 100, 0, 0, 0);
    let ai = ai_of(&world, MOB);
    assert_eq!(ai.target, 0);
    assert_eq!(ai.global_aggro, -25);
}

/// A guard and a passive monster, optionally sharing an NPC clan, with
/// `GuardAttackAggroMob` on.
fn guard_world(shared_clan: bool) -> World {
    let (mut world, ..) = combat_test_world();
    world.cfg.npc.guard_attack_aggro_mob = true;
    for (id, type_name) in [(GUARD_ID, "Guard"), (MOB_ID, "Monster")] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = type_name.into();
        t.level = 20;
        t.base_hp_max = 500.0;
        t.collision_radius = 10.0;
        if shared_clan {
            t.clans = vec!["town".into()];
        }
        world.data.npc_data.insert_for_test(t);
    }
    // A player about keeps the region thinking.
    let _rx = ingame_caster(&mut world, 1, ME, 900, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 300, 0, 0);
    world
}

/// `Npc.isAutoAttackable` for an `Attackable` asker:
/// `!isInMyClan && (isChaos || getHating(this) > 0)`.
#[test]
fn a_guard_may_attack_only_a_monster_it_hates_outside_its_clan() {
    use crate::game_loop::combat::target::attackable::is_auto_attackable;
    let mut world = guard_world(false);
    assert!(!is_auto_attackable(&world, GUARD_OID, MOB), "unhated");
    add_hate(&mut world, GUARD_OID, MOB, 5.0, 0.0);
    assert!(is_auto_attackable(&world, GUARD_OID, MOB), "hated");

    let mut world = guard_world(true);
    add_hate(&mut world, GUARD_OID, MOB, 5.0, 0.0);
    assert!(
        !is_auto_attackable(&world, GUARD_OID, MOB),
        "hated, but in the guard's clan"
    );
}

/// `guard_mob_scan` (`GuardAttackAggroMob`): a hated monster that shares the
/// guard's clan is not taken, so no guard around is drawn in.
#[test]
fn a_guards_scan_spares_a_hated_monster_of_its_clan() {
    for shared in [false, true] {
        let mut world = guard_world(shared);
        add_test_npc(&mut world, GUARD2_OID, GUARD_ID, "Guard", 20, -100, 0, 0);
        for g in [GUARD_OID, GUARD2_OID] {
            world.comp_mut::<NpcAi>(g).global_aggro = 0;
        }
        add_hate(&mut world, GUARD_OID, MOB, 5.0, 0.0);
        ai::npc_ai_tick(&mut world);
        assert_eq!(
            hate_on(&world, GUARD2_OID, MOB) > 0.0,
            !shared,
            "shared clan {shared}"
        );
    }
}

/// `onActionForgetObject`'s `abortCast(sc -> sc.getTarget() == object)`
/// behind `canAbortCast` (`getTarget() == null`): a mob with nothing selected
/// stops a cast at a player who leaves its block, whichever of the two walks
/// away; one whose target is that player keeps casting (the notify precedes
/// `setTarget(null)`). A player still in view is no forget.
#[test]
fn a_cast_at_a_departing_player_stops_only_when_the_mob_has_nothing_selected() {
    const FAR_X: i32 = 3 * 2048 + 100;
    for (case, target, mover, x, aborted) in [
        ("no target", 0, ME, FAR_X, true),
        ("targets the player", ME, ME, FAR_X, false),
        ("the mob walks away", 0, MOB, FAR_X, true),
        ("still in view", 0, ME, 2048 + 100, false),
    ] {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
        add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
        aim(&mut world, MOB, target);
        world
            .objects
            .add_components(&MOB, Casting(cast_of(4001, ME)));
        world.position_mut(mover).x = x;
        if mover == MOB {
            visibility::update_npc_region(&mut world, MOB);
        } else {
            visibility::update_region(&mut world, ME);
        }
        assert_eq!(
            !world.objects.has_component::<Casting>(&MOB),
            aborted,
            "{case}"
        );
    }
}

fn buff(id: i32, abnormal: &str) -> Skill {
    Skill {
        id,
        level: 1,
        name: abnormal.into(),
        is_continuous: true,
        is_debuff: false,
        effect_point: 100,
        target_type: TargetType::None_,
        magic_type: 1,
        cast_range: 600,
        effect_range: 900,
        abnormal_type: abnormal.into(),
        abnormal_level: 1,
        abnormal_time: 60,
        ..Default::default()
    }
}

fn wear(world: &mut World, oid: i32, skill_id: i32, abnormal: &str) {
    world.objects.add_components(
        &oid,
        data::model::components::skills::Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id,
            abnormal_type: abnormal.into(),
            abnormal_level: 1,
            ..test_buff()
        }]),
    );
}

/// Two pack mobs with `BUFF_A` and `BUFF_B`. The caster already wears B, its
/// mate A, so A can only go to the caster and B only to the mate. The caster
/// is walking, so `doCast` refuses ("Attackables cannot cast while moving")
/// and every buff's `skillTargetReconsider` runs.
fn buff_world() -> World {
    let (mut world, ..) = combat_test_world();
    let a = buff(BUFF_A, "R49_A");
    let b = buff(BUFF_B, "R49_B");
    let mut t = data::npc_data::default_template(MOB_ID);
    t.type_name = "Monster".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.base_mp_max = 500.0;
    t.collision_radius = 10.0;
    t.clans = vec!["r49_pack".into()];
    t.skill_list = vec![(BUFF_A, 1), (BUFF_B, 1)];
    world.data.npc_data.insert_for_test(t);
    world.data.skill_data.insert_for_test(a);
    world.data.skill_data.insert_for_test(b);
    world.data.npc_ai_skills =
        NpcAiSkillIndex::build(&world.data.npc_data, &world.data.skill_data).into();
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 0, 0, 0);
    add_test_npc(&mut world, MATE, MOB_ID, "Monster", 20, 50, 0, 0);
    wear(&mut world, MOB, BUFF_B, "R49_B");
    wear(&mut world, MATE, BUFF_A, "R49_A");
    world.objects.add_components(
        &MOB,
        data::model::components::space::Movement(data::model::movement::MoveData {
            dest_x: 500,
            ..Default::default()
        }),
    );
    world
}

/// `thinkActive`'s minion loop has no `return`: each buff that finds a
/// target is `setTarget` and cast, so the AI target ends on the last one's
/// (the mate). The random walk's loop stops at the first (the caster).
#[test]
fn the_minion_idle_buff_tries_every_buff_the_random_walk_only_the_first() {
    let mut world = buff_world();
    assert!(crate::game_loop::npc::cast::try_idle_buff(
        &mut world, MOB, false
    ));
    assert_eq!(world.comp::<NpcAi>(MOB).target, MOB);

    let mut world = buff_world();
    assert!(crate::game_loop::npc::cast::try_idle_buff(
        &mut world, MOB, true
    ));
    assert_eq!(world.comp::<NpcAi>(MOB).target, MATE);
}
