//! A summon drawn into what its owner did: Orfen pulls it, a guard hunts it.
//! Every roll is forced.

use super::*;
use data::model::components::summons::{ServitorOf, SummonRef};
use data::model::npc::NpcAi;

const ME: i32 = 4601;
const SUMMON: i32 = NPC_OID + 60;
const GUARD_OID: i32 = NPC_OID + 61;
const ORFEN_OID: i32 = NPC_OID + 62;
const GUARD_ID: i32 = 41_600;
const SUMMON_ID: i32 = 12_077;
const SEEN_SKILL: i32 = 7_046;

fn own_servitor(world: &mut World, owner: i32, x: i32, y: i32) {
    add_test_npc(world, SUMMON, SUMMON_ID, "Servitor", 20, x, y, 0);
    world.set_summon_owner(
        SUMMON,
        ServitorOf {
            following: true,
            ..servitor_of(owner)
        },
    );
    world.objects.add_components(
        &owner,
        SummonRef {
            servitors: vec![SUMMON],
            pet: None,
        },
    );
}

fn orfen_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = data::npc_data::default_template(crate::game_loop::npc::bosses::orfen::ORFEN);
    t.type_name = "RaidBoss".into();
    t.level = 50;
    t.base_hp_max = 10_000.0;
    t.base_mp_max = 10_000.0;
    world.data.npc_data.insert_for_test(t);
    world.data.skill_data.insert_for_test(Skill {
        id: SEEN_SKILL,
        level: 1,
        effect_point: 100,
        ..Default::default()
    });
    (world, db, l)
}

/// Orfen's `onSkillSee` on a summon's cast pulls the owner's servitor onto
/// her (`teleToLocation(npc.getLocation())`, her heading too) and names the
/// owner; the owner stays where they are. Out of 1000 of her, the summon is
/// left alone.
#[test]
fn orfen_pulls_a_casting_summon_onto_herself() {
    let (mut world, _db, _l) = orfen_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 1_200, 0);
    add_test_npc(
        &mut world,
        ORFEN_OID,
        crate::game_loop::npc::bosses::orfen::ORFEN,
        "RaidBoss",
        50,
        0,
        0,
        0,
    );
    world.position_mut(ORFEN_OID).heading = 16_384;
    own_servitor(&mut world, ME, 1_500, 0);

    world.force_roll(0);
    crate::game_loop::npc::bosses::orfen::on_skill_seen(
        &mut world, ORFEN_OID, ME, true, SEEN_SKILL, 1,
    );
    assert_eq!(pos(&world, SUMMON), (1_500, 0), "out of range: left alone");

    world.position_mut(SUMMON).x = 600;
    drain(&mut rx);
    world.force_rolls([0, 2]);
    crate::game_loop::npc::bosses::orfen::on_skill_seen(
        &mut world, ORFEN_OID, ME, true, SEEN_SKILL, 1,
    );
    assert_eq!(pos(&world, SUMMON), (0, 0), "pulled onto her");
    assert_eq!(world.position(SUMMON).heading, 16_384, "with her heading");
    assert_eq!(pos(&world, ME), (1_200, 0), "the owner stays put");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == 0x30 && p.windows(4).any(|w| w == 1_000_030i32.to_le_bytes())),
        "the third line"
    );
}

fn guard_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = data::npc_data::default_template(GUARD_ID);
    t.type_name = "Guard".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    (world, db, l)
}

/// The guard scan visits summons: the summon of a PK (`asPlayer()` is its
/// owner) gets the guard's 1 hate even with its owner out of the 500; a clean
/// owner's summon is let be.
#[test]
fn a_guard_notices_a_pks_summon() {
    for reputation in [0, -500] {
        let (mut world, _db, _l) = guard_world();
        let _rx = ingame_caster(&mut world, 1, ME, 900, 0);
        add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
        own_servitor(&mut world, ME, 300, 0);
        world.player_mut(ME).reputation = reputation;
        world.comp_mut::<NpcAi>(GUARD_OID).global_aggro = 0;

        ai::npc_ai_tick(&mut world);

        let want = if reputation < 0 { 1.0 } else { 0.0 };
        assert_eq!(hate_on(&world, GUARD_OID, SUMMON), want, "rep {reputation}");
        assert_eq!(
            hate_on(&world, GUARD_OID, ME),
            0.0,
            "the owner is out of range"
        );
    }
}
