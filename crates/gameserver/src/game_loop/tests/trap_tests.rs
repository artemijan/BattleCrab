use super::*;
use crate::game_loop::skills::trap;
use data::model::components::summons::Trap;
use network::server_packets::{opcodes, sm_ids};

const OWNER: i32 = 3001;
const STRANGER: i32 = 3002;
const MATE: i32 = 3003;
const MOB: i32 = NPC_OID + 40;

const FIRE_TRAP: i32 = 514;
const POISON_TRAP: i32 = 515;

struct Rx {
    owner: UnboundedReceiver<bytes::Bytes>,
    stranger: UnboundedReceiver<bytes::Bytes>,
    mate: UnboundedReceiver<bytes::Bytes>,
}

fn trap_world() -> (World, Rx) {
    let (mut world, ..) = combat_test_world();
    let owner = ingame_caster(&mut world, 1, OWNER, 0, 0);
    let stranger = ingame_caster(&mut world, 2, STRANGER, 300, 0);
    let mate = ingame_caster(&mut world, 3, MATE, 0, 300);
    make_party(&mut world, &[OWNER, MATE], LootRule::Random);
    for (id, level) in [
        (FIRE_TRAP, 1),
        (POISON_TRAP, 1),
        (5267, 1),
        (5268, 1),
        (623, 1),
        (624, 1),
    ] {
        let mut skill = dist::skills().get(id, level).unwrap().clone();
        // The poison lands 80 times in 100 on the dist; -1 skips the roll so
        // the assertion on it is not flaky.
        if id == 5268 {
            assert_eq!(skill.activate_rate, 80, "the dist's rate");
            skill.activate_rate = -1;
        }
        world.data.skill_data.insert_for_test(skill);
    }
    for npc in [13037, 13046] {
        let t = dist::npcs().get(npc).unwrap().clone();
        world.data.npc_data.insert_for_test(t);
    }
    (
        world,
        Rx {
            owner,
            stranger,
            mate,
        },
    )
}

fn lay(world: &mut World, skill_id: i32) -> i32 {
    let skill = dist::skills().get(skill_id, 1).unwrap().clone();
    effects::apply_skill_effects(world, OWNER, OWNER, &skill);
    trap::trap_of(world, OWNER).expect("a trap")
}

fn saw(rx: &mut UnboundedReceiver<bytes::Bytes>, oid: i32) -> bool {
    drain(rx).iter().any(|p| is_for(p, opcodes::NPC_INFO, oid))
}

#[test]
fn a_trap_is_hidden_from_strangers() {
    let (mut world, mut rx) = trap_world();
    drain(&mut rx.owner);
    drain(&mut rx.stranger);
    drain(&mut rx.mate);
    let first = lay(&mut world, POISON_TRAP);
    assert!(saw(&mut rx.owner, first));
    assert!(saw(&mut rx.mate, first));
    assert!(!saw(&mut rx.stranger, first));
    assert!(trap::can_be_seen(&world, first, OWNER));
    assert!(!trap::can_be_seen(&world, first, STRANGER));
    assert!(
        crate::game_loop::combat::target::attackable::is_auto_attackable(&world, STRANGER, first),
        "open to whoever cannot see it"
    );

    let second = lay(&mut world, POISON_TRAP);
    assert_ne!(first, second);
    assert!(
        !world.objects.has_component::<Trap>(&first),
        "the first is gone"
    );
}

#[test]
fn an_area_trap_goes_off_on_a_monster_in_range() {
    let (mut world, mut rx) = trap_world();
    let oid = lay(&mut world, POISON_TRAP);
    advance_ticks(&mut world, 30);
    assert!(!world.comp::<Trap>(oid).triggered);

    add_test_npc(&mut world, MOB, 20001, "Monster", 40, 150, 0, 0);
    drain(&mut rx.stranger);
    advance_ticks(&mut world, 12);
    assert!(world.comp::<Trap>(oid).triggered);
    assert!(
        saw(&mut rx.stranger, oid),
        "a triggered trap is shown to all"
    );
    advance_ticks(&mut world, 60);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, MOB, 5268
    ));
    assert!(
        !world.objects.has_component::<Trap>(&oid),
        "gone after the cast"
    );
    assert!(trap::trap_of(&world, OWNER).is_none());
}

#[test]
fn fire_trap_waits_for_a_victim() {
    let (mut world, mut rx) = trap_world();
    let oid = lay(&mut world, FIRE_TRAP);
    add_test_npc(&mut world, MOB, 20001, "Monster", 40, 250, 0, 0);
    advance_ticks(&mut world, 50);
    assert!(
        !world.comp::<Trap>(oid).triggered,
        "the monster is outside 100"
    );
    crate::game_loop::npc::relocate_npc(&mut world, MOB, 80, 0, 0, 0);
    let hp = world.vitals(MOB).cur_hp;
    drain(&mut rx.owner);
    advance_ticks(&mut world, 40);
    assert!(world.vitals(MOB).cur_hp < hp);
    assert!(has_sm(
        &drain(&mut rx.owner),
        sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2
    ));
    assert_eq!(hate_on(&world, MOB, oid), 0.0);
}

#[test]
fn an_idle_trap_expires() {
    let (mut world, mut rx) = trap_world();
    let oid = lay(&mut world, FIRE_TRAP);
    drain(&mut rx.owner);
    drain(&mut rx.stranger);
    advance_ticks(&mut world, 170);
    let social = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx)
            .iter()
            .any(|p| p.first() == Some(&opcodes::SOCIAL_ACTION))
    };
    assert!(social(&mut rx.owner));
    assert!(!social(&mut rx.stranger));
    advance_ticks(&mut world, 160);
    assert!(!world.objects.has_component::<Trap>(&oid));
}

#[test]
fn detect_trap_reveals_a_flagged_owners_trap() {
    let (mut world, mut rx) = trap_world();
    let oid = lay(&mut world, POISON_TRAP);
    let detect = dist::skills().get(623, 1).unwrap().clone();
    crate::game_loop::npc::relocate_npc(&mut world, oid, 250, 0, 0, 0);

    drain(&mut rx.stranger);
    effects::apply_skill_effects(&mut world, STRANGER, oid, &detect);
    assert!(!saw(&mut rx.stranger, oid), "innocent owner");
    assert!(
        crate::game_loop::skills::affect::targets_affected(&mut world, STRANGER, STRANGER, &detect)
            .contains(&oid)
    );

    world.objects.add_components(
        &OWNER,
        data::model::components::combat::PvpState {
            flag: 1,
            ..Default::default()
        },
    );
    effects::apply_skill_effects(&mut world, STRANGER, oid, &detect);
    assert!(saw(&mut rx.stranger, oid));
    assert!(trap::can_be_seen(&world, oid, STRANGER));
}

#[test]
fn defuse_needs_to_see_the_trap() {
    let (mut world, mut rx) = trap_world();
    let oid = lay(&mut world, POISON_TRAP);
    let defuse = dist::skills().get(624, 1).unwrap().clone();
    drain(&mut rx.stranger);
    effects::apply_skill_effects(&mut world, STRANGER, oid, &defuse);
    assert!(has_sm(&drain(&mut rx.stranger), sm_ids::INVALID_TARGET));
    assert!(world.objects.has_component::<Trap>(&oid));

    drain(&mut rx.mate);
    effects::apply_skill_effects(&mut world, MATE, oid, &defuse);
    assert!(has_sm(
        &drain(&mut rx.mate),
        sm_ids::THE_TRAP_DEVICE_HAS_BEEN_STOPPED
    ));
    assert!(!world.objects.has_component::<Trap>(&oid));
    assert!(trap::trap_of(&world, OWNER).is_none());
}
