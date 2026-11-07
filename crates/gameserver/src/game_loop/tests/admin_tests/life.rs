//! `AdminHeal`, `AdminKill` and `AdminRes` against Java.

use super::*;
use model::components::combat::TargetRef;
use server_packets::sm_ids;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn gm(world: &mut World, cmd: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
}

fn sms(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

/// A pool of 100 (the dummy players have none) at `value`.
fn set_hp(world: &mut World, oid: i32, value: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    v.max_hp = 100;
    v.cur_hp = value;
}

fn dead(world: &World, oid: i32) -> bool {
    world.objects.get_component::<Vitals>(&oid).unwrap().dead
}

/// `//heal <radius>` heals everything the GM can see, whatever the radius,
/// but not the GM; `//heal <name>` heals that player.
#[test]
fn heal_radius_is_only_printed() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 9201, 100);
    set_position(&mut world, 9201, (0, 0, 0));
    let _p_rx = ingame_player(&mut world, 2, 9202, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 300, 0, 0);
    for oid in [9201, 9202, NPC_OID] {
        set_hp(&mut world, oid, 1.0);
    }
    drain(&mut gm_rx);

    gm(&mut world, "admin_heal 1");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Healed within 1 unit radius."]);
    assert!(hp(&world, 9202) > 1.0, "the player 0 units away");
    assert!(hp(&world, NPC_OID) > 1.0, "the NPC 300 units away");
    assert_eq!(hp(&world, 9201), 1.0, "never the GM");

    gm(&mut world, "admin_heal P9201");
    assert!(hp(&world, 9201) > 1.0, "by name");
}

/// `//kill` refusals: no creature selected, a word that is neither a name nor
/// a radius, a bad radius after a name.
#[test]
fn kill_refusals() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 9203, 100);
    let _p_rx = ingame_player(&mut world, 2, 9204, 0, 0, 0);
    drain(&mut gm_rx);

    gm(&mut world, "admin_kill");
    assert_eq!(sms(&drain(&mut gm_rx)), [sm_ids::INVALID_TARGET]);
    gm(&mut world, "admin_kill nobody");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Usage: //kill <player_name | radius>"]
    );
    gm(&mut world, "admin_kill P9204 far");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Invalid radius."]);
    assert!(!dead(&world, 9204));
}

/// `//kill_monster` is `//kill`: a player selection dies too. `//kill <name>
/// <radius>` spares the named player at its centre.
#[test]
fn kill_monster_is_kill_and_the_named_centre_survives() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 9205, 100);
    let _p_rx = ingame_player(&mut world, 2, 9206, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    drain(&mut gm_rx);

    gm(&mut world, "admin_kill P9206 500");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Killed all characters within a 500 unit radius."]
    );
    assert!(dead(&world, NPC_OID), "the NPC beside them");
    assert!(!dead(&world, 9206), "the named centre");
    assert!(!dead(&world, 9205), "never the GM");

    world.objects.add_components(&9205, TargetRef(Some(9206)));
    gm(&mut world, "admin_kill_monster");
    assert!(
        dead(&world, 9206),
        "a player selection dies to //kill_monster"
    );
}

/// `//res` answers and the NPC selection; `//res_monster <radius>` falls
/// through to its target check.
#[test]
fn res_forms() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 9207, 100);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    drain(&mut gm_rx);

    gm(&mut world, "admin_res foo");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Enter a valid player name or radius."]
    );
    gm(&mut world, "admin_res_monster x");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Enter a valid radius."]);

    // Nothing selected: the sweep's line, then INVALID_TARGET.
    gm(&mut world, "admin_res_monster 300");
    let pkts = drain(&mut gm_rx);
    assert_eq!(
        texts(&pkts),
        ["Resurrected all non-players within a 300 unit radius."]
    );
    assert!(sms(&pkts).contains(&sm_ids::INVALID_TARGET));

    // `//res` on an NPC selection revives it, to the respawn share.
    {
        let v = world.objects.get_component_mut::<Vitals>(&NPC_OID).unwrap();
        v.dead = true;
        v.cur_hp = 0.0;
    }
    world
        .objects
        .add_components(&9207, TargetRef(Some(NPC_OID)));
    gm(&mut world, "admin_res");
    assert!(!dead(&world, NPC_OID), "an NPC selection is revived");
    let max = world
        .objects
        .get_component::<Vitals>(&NPC_OID)
        .unwrap()
        .max_hp as f64;
    assert_eq!(
        hp(&world, NPC_OID),
        max * world.cfg.character.respawn_restore_hp / 100.0
    );
}

/// `//res` gives a player back all the exp the death cost.
#[test]
fn res_restores_the_death_exp() {
    let (mut world, ..) = admin_world();
    let _gm_rx = ingame_player_access(&mut world, 1, 9208, 100);
    let _p_rx = ingame_player(&mut world, 2, 9209, 0, 0, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&9209).unwrap();
        p.exp = 5000;
        p.lost_exp_on_death = 700;
    }
    world
        .objects
        .get_component_mut::<Vitals>(&9209)
        .unwrap()
        .dead = true;
    gm(&mut world, "admin_res P9209");
    let p = world.objects.get_component::<Player>(&9209).unwrap();
    assert_eq!((p.exp, p.lost_exp_on_death), (5700, 0));
    assert!(!dead(&world, 9209));
}
