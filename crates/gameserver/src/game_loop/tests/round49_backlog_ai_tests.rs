//! Round 49 backlog, Attackable target tail
//! (`parity-audit-2026-12-24-round49-backlog-ai.md`): the NPC cast abort on
//! `FORGET_OBJECT`, the minion idle-buff loop, `Npc.isAutoAttackable`'s
//! summon arm, and `getHating`'s write-back behind `isAutoAttackable`.
//! Deterministic: every draw has a single candidate, and no wall clock is
//! read.

use super::*;
use crate::data::npc_ai_skills::NpcAiSkillIndex;
use crate::model::components::combat::Casting;
use crate::model::components::space::Position;
use crate::model::npc::NpcAi;
use crate::model::skill::Skill;
use crate::model::skill::target::TargetType;

const ME: i32 = 4901;
const MOB_ID: i32 = 41_900;
const FOLK_ID: i32 = 41_901;
const MOB: i32 = NPC_OID + 4_900;
const MATE: i32 = NPC_OID + 4_901;
const FOLK: i32 = NPC_OID + 4_902;
const SUMMON: i32 = NPC_OID + 4_903;
const BUFF_A: i32 = 49_001;
const BUFF_B: i32 = 49_002;

fn aim(world: &mut World, npc: i32, target: i32) {
    world
        .objects
        .get_component_mut::<NpcAi>(&npc)
        .unwrap()
        .target = target;
}

/// A cast by `npc` aimed at `target`, not yet launched.
fn casting_at(world: &mut World, npc: i32, target: i32) {
    world.objects.add_components(
        &npc,
        Casting(crate::model::CastState {
            skill_id: 4001,
            skill_level: 1,
            skill_sub_level: 0,
            target_object_id: target,
            seq: 1,
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            item_potion: false,
            targets: None,
            shift: false,
        }),
    );
}

const FAR_X: i32 = 3 * 2048 + 100;

/// `onActionForgetObject`'s `abortCast(sc -> sc.getTarget() == object)`
/// behind `canAbortCast` (`getTarget() == null`): a mob with nothing selected
/// stops a cast at a player who leaves its block; one whose target is that
/// player keeps casting (the notify precedes `setTarget(null)`).
#[test]
fn a_cast_at_a_departing_player_stops_only_when_the_mob_has_nothing_selected() {
    for (case, target, aborted) in [("no target", 0, true), ("targets the player", ME, false)] {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
        add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
        aim(&mut world, MOB, target);
        casting_at(&mut world, MOB, ME);
        world.objects.get_component_mut::<Position>(&ME).unwrap().x = FAR_X;
        visibility::update_region(&mut world, ME);
        assert_eq!(
            !world.objects.has_component::<Casting>(&MOB),
            aborted,
            "{case}"
        );
    }
}

/// The NPC as the mover: a mob with nothing selected that walks out of the
/// block of the player its cast aims at stops the cast.
#[test]
fn a_mob_walking_away_from_its_cast_target_stops_the_cast() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    casting_at(&mut world, MOB, ME);
    world.objects.get_component_mut::<Position>(&MOB).unwrap().x = FAR_X;
    visibility::update_npc_region(&mut world, MOB);
    assert!(!world.objects.has_component::<Casting>(&MOB));
}

/// A cast at a player still in view is no forget.
#[test]
fn a_cast_at_a_player_still_in_view_keeps_going() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    casting_at(&mut world, MOB, ME);
    world.objects.get_component_mut::<Position>(&ME).unwrap().x = 2048 + 100;
    visibility::update_region(&mut world, ME);
    assert!(world.objects.has_component::<Casting>(&MOB));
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
        crate::model::components::skills::Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id,
            abnormal_type: abnormal.into(),
            abnormal_level: 1,
            ..test_buff()
        }]),
    );
}

/// Two pack mobs with BUFF_A and BUFF_B. The caster already wears B, its
/// mate A, so A can only go to the caster and B only to the mate. The caster
/// is walking, so `doCast` refuses ("Attackables cannot cast while moving")
/// and every buff's `skillTargetReconsider` runs.
fn buff_world() -> World {
    let (mut world, ..) = combat_test_world();
    let a = buff(BUFF_A, "R49_A");
    let b = buff(BUFF_B, "R49_B");
    let mut t = crate::data::npc_data::default_template(MOB_ID);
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
        crate::model::components::space::Movement(crate::model::movement::MoveData {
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
    assert_eq!(
        world.objects.get_component::<NpcAi>(&MOB).unwrap().target,
        MOB
    );

    let mut world = buff_world();
    assert!(crate::game_loop::npc::cast::try_idle_buff(
        &mut world, MOB, true
    ));
    assert_eq!(
        world.objects.get_component::<NpcAi>(&MOB).unwrap().target,
        MATE
    );
}

fn summon_world() -> World {
    use crate::model::components::summons::ServitorOf;
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, SUMMON, 12077, "Servitor", 5, 50, 50, 0);
    world.objects.add_components(
        &SUMMON,
        ServitorOf {
            owner_object_id: ME,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    world
}

/// `Npc.isAutoAttackable`'s "Summons can attack NPCs.": a summon may attack
/// a guard, a merchant or any folk, not only a monster — but not the classes
/// that answer without `super` (`Defender`, `Artefact`, the siege towers).
#[test]
fn a_summon_may_attack_any_npc_whose_class_reaches_npc() {
    use crate::game_loop::combat::target::is_auto_attackable;
    for (i, (type_name, open)) in [
        ("Monster", true),
        ("Guard", true),
        ("Merchant", true),
        ("Folk", true),
        ("Teleporter", true),
        ("Defender", false),
        ("Artefact", false),
        ("ControlTower", false),
        ("FortCommander", false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut world = summon_world();
        let npc_id = FOLK_ID + 10 + i as i32;
        add_test_npc(&mut world, FOLK, npc_id, type_name, 20, 200, 0, 0);
        assert_eq!(
            is_auto_attackable(&world, SUMMON, FOLK),
            open,
            "{type_name}"
        );
    }
}

/// A guard hating a hidden NPC: `isAutoAttackable` answers no, and the
/// `getHating` write-back strikes the entry off once settled; a dead one
/// keeps its entry with the hate stopped.
#[test]
fn is_auto_attackable_owes_the_get_hating_write_back() {
    use crate::game_loop::combat::target::is_auto_attackable;
    use crate::game_loop::npc::ai::hate::settle_hate_write_backs;
    let (mut world, ..) = combat_test_world();
    add_test_npc(&mut world, MOB, MOB_ID, "Guard", 20, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Monster", 20, 200, 0, 0);
    add_test_npc(&mut world, MATE, FOLK_ID, "Monster", 20, 250, 0, 0);
    add_hate(&mut world, MOB, FOLK, 50.0, 10.0);
    add_hate(&mut world, MOB, MATE, 50.0, 10.0);
    world
        .objects
        .add_components(&FOLK, crate::model::components::space::HiddenNpc);
    world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&MATE)
        .unwrap()
        .dead = true;

    assert!(!is_auto_attackable(&world, MOB, FOLK));
    assert!(!is_auto_attackable(&world, MOB, MATE));
    let aggro = |world: &World, t: i32| {
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&MOB)
            .unwrap()
            .0
            .get(&t)
            .map(|i| i.hate)
    };
    assert_eq!(aggro(&world, FOLK), Some(50.0));
    settle_hate_write_backs(&mut world);
    assert_eq!(aggro(&world, FOLK), None, "hidden: struck off");
    assert_eq!(aggro(&world, MATE), Some(0.0), "dead: hate stopped");
    assert!(world.pending_hate_write_backs.borrow().is_empty());
}
