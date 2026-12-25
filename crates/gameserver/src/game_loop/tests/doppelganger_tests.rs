//! Clone Attack's clones (`SummonHallucination`, `Doppelganger`), from
//! Salvation's Java, on the real dist skill and Incarnation template.

use super::*;
use crate::game_loop::npc::doppelganger;
use data::model::components::summons::{Doppelganger, SummonedNpcs};
use data::model::skill::effects::SkillEffect;
use network::server_packets::{opcodes, sm_ids};

pub(super) const OWNER: i32 = 3001;
const STRANGER: i32 = 3002;
pub(super) const MOB: i32 = NPC_OID + 50;
const CLONE_ATTACK: i32 = 10532;
const INCARNATION: i32 = 13302;

pub(super) fn world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = combat_test_world();
    let owner = ingame_caster(&mut world, 1, OWNER, 0, 0);
    let stranger = ingame_caster(&mut world, 2, STRANGER, 300, 0);
    let t = dist::npcs().get(INCARNATION).unwrap().clone();
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, MOB, 20001, "Monster", 40, 30, 0, 0);
    (world, owner, stranger)
}

pub(super) fn clone_attack(world: &mut World) -> Vec<i32> {
    let skill = dist::skills().get(CLONE_ATTACK, 1).unwrap().clone();
    let summon: Vec<_> = skill
        .effects
        .iter()
        .filter(|e| matches!(e, SkillEffect::SummonHallucination { .. }))
        .cloned()
        .collect();
    let skill = data::model::skill::Skill {
        effects: summon,
        ..skill
    };
    effects::apply_skill_effects(world, OWNER, MOB, &skill);
    clones(world)
}

fn clones(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<SummonedNpcs>(&OWNER)
        .map(|l| l.0.clone())
        .unwrap_or_default()
}

#[test]
fn clone_attack_parses() {
    let skill = dist::skills().get(CLONE_ATTACK, 1).unwrap();
    assert!(skill.effects.iter().any(|e| matches!(
        e,
        SkillEffect::SummonHallucination {
            npc_id: INCARNATION,
            npc_count: 3,
            despawn_ms: 17000
        }
    )));
}

/// Three clones beside the target, drawn as the summoner (CLONE carries the
/// summoner's id), carrying the summoner's buffs and following them.
#[test]
fn clones_look_like_the_summoner() {
    let (mut world, _owner, mut stranger) = world();
    land_skill_on_target(&mut world, 1068, OWNER);
    drain(&mut stranger);
    let clones = clone_attack(&mut world);
    assert_eq!(clones.len(), 3);
    let infos = drain(&mut stranger);
    for &c in &clones {
        assert!(world.objects.has_component::<Doppelganger>(&c));
        let pos = world.objects.get_component::<Position>(&c).unwrap();
        // Each step is at most 20 on each axis from the last.
        assert!((pos.x - 30).abs() <= 60 && pos.y.abs() <= 60);
        let npc = world
            .objects
            .get_component::<data::model::npc::Npc>(&c)
            .unwrap();
        assert_eq!(npc.clone_object_id, OWNER);
        let info = infos
            .iter()
            .find(|p| p[0] == opcodes::NPC_INFO && p[1..5] == c.to_le_bytes())
            .expect("NpcInfo for the clone");
        assert!(
            info.windows(4).any(|w| w == OWNER.to_le_bytes()),
            "the CLONE block names the summoner"
        );
        assert!(crate::game_loop::skills::abnormal::has_buff(
            &world, c, 1068
        ));
        assert!(
            world
                .objects
                .get_component::<data::model::components::space::NpcFollow>(&c)
                .is_some_and(|f| f.target_object_id == OWNER)
        );
    }
    assert_eq!(
        crate::game_loop::combat::target::attackable::is_auto_attackable(
            &world, STRANGER, clones[0]
        ),
        crate::game_loop::combat::target::attackable::is_auto_attackable(&world, STRANGER, OWNER),
        "attackable as its summoner is"
    );
}

/// Once a second each clone swings at the target, and the summoner hears it
/// under the clone's name. F48: out of reach it holds off.
#[test]
fn clones_hit_the_target() {
    let (mut world, mut owner, _) = world();
    let clones = clone_attack(&mut world);
    // Keep them where they are, so reach is what is tested.
    for &c in &clones {
        world
            .objects
            .remove_component::<data::model::components::space::NpcFollow>(&c);
    }
    let hp = world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp;
    drain(&mut owner);
    advance_ticks(&mut world, 30);
    assert!(world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp < hp);
    let out = drain(&mut owner);
    assert!(has_sm(&out, sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2));

    crate::game_loop::npc::relocate_npc(&mut world, MOB, 1500, 0, 0, 0);
    advance_ticks(&mut world, 10);
    let hp = world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp;
    advance_ticks(&mut world, 30);
    assert_eq!(
        world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp,
        hp,
        "nothing reaches 1500 away"
    );
}

/// The clones go after `despawnDelay` (17 s).
#[test]
fn clones_expire() {
    let (mut world, ..) = world();
    let clones = clone_attack(&mut world);
    advance_ticks(&mut world, 160);
    assert!(world.objects.has_component::<Doppelganger>(&clones[0]));
    advance_ticks(&mut world, 20);
    for c in clones {
        assert!(!world.objects.has_component::<Doppelganger>(&c));
        assert!(world.objects.get_component::<Position>(&c).is_none());
    }
    assert!(clones_of_owner_empty(&world));
}

fn clones_of_owner_empty(world: &World) -> bool {
    clones(world).is_empty()
}

/// F46: they go when the summoner dies; F47: when the summoner teleports.
#[test]
fn death_and_teleport_end_them() {
    let (mut world, ..) = world();
    let first = clone_attack(&mut world);
    crate::game_loop::death::player_do_die(&mut world, OWNER, MOB);
    assert!(clones_of_owner_empty(&world));
    assert!(!doppelganger::is_doppelganger(&world, first[0]));

    crate::game_loop::death::do_revive(&mut world, OWNER);
    let second = clone_attack(&mut world);
    assert_eq!(second.len(), 3);
    crate::game_loop::death::teleport_player(&mut world, OWNER, 5000, 5000, 0);
    assert!(clones_of_owner_empty(&world));
}
