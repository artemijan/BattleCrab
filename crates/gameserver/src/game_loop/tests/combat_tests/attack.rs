use super::*;
use crate::game_loop::tests::npc_tests::{
    expect_selection, next_packet, second_click_walks_there, select,
};
use commons::number::ToNumber;

#[test]
fn action_on_monster_colors_target_and_never_talks() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 3, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.player_mut(3001).level = 8;

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    next_packet(&mut rx, server_packets::opcodes::VALIDATE_LOCATION);
    assert_eq!(expect_selection(&mut rx), 5, "player 8 vs monster 3");

    second_click_walks_there(&mut world, &mut rx, "a monster");
}

#[test]
fn a_swing_that_lands_by_day_misses_at_night() {
    /// One in-game day is 4 real hours from the epoch: an exact multiple is
    /// midnight, half past it noon.
    const IG_DAY_MS: i64 = 14_400_000;
    let midnight = 1_800_000_000_000 - (1_800_000_000_000 % IG_DAY_MS);

    let swing_at = |now: i64| -> (f64, f64) {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        world.forced_now_millis = Some(now);
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = NPC_OID + 21;
        spawn_monster(&mut world, npc_oid, 30, 0, 100_000);

        select(&mut world, &mut a_rx, npc_oid);

        let accuracy = pcs(&world, 3001).accuracy;
        let evasion = pcs(&world, npc_oid).evasion;
        let chance = |night: bool| {
            let condition = world.data.hit_condition_bonus.condition_bonus(
                0,
                0,
                model::movement::Position::Back,
                night,
            );
            (f64::from((80 + (2 * (accuracy - evasion))) * 10) * condition).clamp(200.0, 980.0)
        };
        // A swing misses when `chance < roll`, so this roll misses at night and
        // lands by day.
        let roll = chance(true).to_i32() + 1;
        assert!(
            chance(false) >= chance(true) + 2.0,
            "the two chances have to be far enough apart to sit a roll between"
        );
        // Swing rolls: miss, crit, then the random-damage delta, which only a
        // landed hit consumes.
        world.force_rolls([roll, 99, 10]);
        handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
        let before = nvit(&world, npc_oid).cur_hp;
        advance_world(&mut world, 12);
        (before, nvit(&world, npc_oid).cur_hp)
    };

    let (before_day, after_day) = swing_at(midnight + (IG_DAY_MS / 2));
    assert!(
        after_day < before_day,
        "by day the swing lands ({before_day} → {after_day})"
    );

    let (before_night, after_night) = swing_at(midnight);
    assert_eq!(
        after_night, before_night,
        "the same swing at the same roll misses at night"
    );
}

/// Ctrl-click sends opcode 0x01, the same as `ATTACK_REQUEST`: on an unselected
/// target it only selects, on the selected one it attacks.
#[test]
fn ctrl_click_opcode_0x01_selects_then_attacks() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 30;
    spawn_monster(&mut world, npc_oid, 20, 0, 100_000);

    let ctrl_click = [vec![cop::ATTACK], attack_request_body(npc_oid)].concat();
    on_packet(&mut world, 1, &ctrl_click.clone());
    assert_eq!(
        world.comp::<TargetRef>(3001).0,
        Some(npc_oid),
        "0x01 selects the clicked target"
    );
    let packets = drain(&mut a_rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::MY_TARGET_SELECTED),
        "target switch sends MyTargetSelected"
    );
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "the first request does not attack"
    );

    world.force_rolls([0, 99, 10]);
    on_packet(&mut world, 1, &ctrl_click);
    assert_attacking(&world, 3001, "the second Ctrl-click engages");
    assert!(
        has_opcode(&drain(&mut a_rx), server_packets::opcodes::ATTACK),
        "Attack broadcast"
    );
}

/// The shift-click flag of `AttackRequest` is ignored: melee has no `dontMove`,
/// so it chases like a plain click.
#[test]
fn shift_attack_request_chases_because_java_discards_the_flag() {
    let (mut world, mut a_rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 33;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 200);

    send(
        &mut world,
        1,
        cop::ATTACK,
        attack_request_body_shift(npc_oid, true),
    );
    assert_eq!(
        world.comp::<TargetRef>(3001).0,
        Some(npc_oid),
        "the target stays selected"
    );
    assert_attacking(&world, 3001, "the shift byte changes nothing");
    let packets = drain(&mut a_rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::MOVE_TO_PAWN),
        "the chase starts"
    );
    assert!(
        !has_sm(
            &packets,
            server_packets::sm_ids::YOUR_TARGET_IS_OUT_OF_RANGE
        ),
        "and no out-of-range refusal — Java has no melee dontMove to refuse with"
    );

    send(&mut world, 1, cop::ATTACK, attack_request_body(npc_oid));
    assert_attacking(&world, 3001, "a non-shift attack engages too");
}

#[test]
fn attack_out_of_reach_chases_and_monster_retaliates() {
    let (mut world, mut a_rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 8;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 200);

    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    let packets = drain(&mut a_rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::MOVE_TO_PAWN),
        "out of reach: chase starts, no swing yet"
    );
    assert!(!has_opcode(&packets, server_packets::opcodes::ATTACK));

    // Each non-miss swing rolls miss, shield rate, perfect shield, crit and
    // random damage: [0, 0, 0, 99, 10] is a plain hit.
    for _ in 0..8 {
        world.force_rolls([0, 0, 0, 99, 10]);
    }
    let hp_before = pvit(&world, 3001).cur_hp;
    let cp_before = pcp(&world, 3001).cur_cp;
    advance_world(&mut world, 45);

    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::ATTACK, 3001)),
        "player swung after closing in"
    );
    assert!(nvit(&world, npc_oid).cur_hp < 5000.0, "monster took damage");
    assert_eq!(world.comp::<NpcAi>(npc_oid).intention, NpcIntention::Attack);
    assert!(
        world.comp::<Speeds>(npc_oid).running,
        "aggroed monsters run"
    );
    assert!(
        has_opcode(&packets, server_packets::opcodes::CHANGE_MOVE_TYPE),
        "run-mode broadcast"
    );
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::ATTACK, npc_oid)),
        "monster swung back"
    );
    assert!(pvit(&world, 3001).cur_hp < hp_before, "player HP bitten");
    assert_eq!(
        pcp(&world, 3001).cur_cp,
        cp_before,
        "no CP soak from NPC hits"
    );
    assert!(
        has_sm(
            &packets,
            server_packets::sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2
        ),
        "victim damage message"
    );
}

#[test]
fn forced_attack_on_folk_follows_alt_attackable_npcs() {
    use data::model::components::combat::Intent;
    let (mut world, ..) = admin_world();
    add_test_npc(&mut world, NPC_OID, 30080, "Teleporter", 70, 30, 0, 0);
    let _user = ingame_player_access(&mut world, 1, 3001, 0);
    let _gm = ingame_player_access(&mut world, 2, 3002, 100);
    assert!(world.data.admin.access_level(100).allow_peace_attack);

    let attacks = |world: &mut World, cid: u32, oid: i32| {
        world.objects.remove_component::<Intent>(&oid);
        set_target(world, cid, oid, Some(NPC_OID));
        handle_attack_request(world, cid, &attack_request_body(NPC_OID));
        world.objects.has_component::<Intent>(&oid)
    };

    world.cfg.npc.alt_attackable_npcs = true;
    assert!(attacks(&mut world, 1, 3001), "AltAttackableNpcs = True");

    world.cfg.npc.alt_attackable_npcs = false;
    assert!(!attacks(&mut world, 1, 3001), "AltAttackableNpcs = False");
    assert!(
        attacks(&mut world, 2, 3002),
        "allowPeaceAttack overrides it"
    );
}

#[test]
fn forced_attack_never_reaches_an_artefact() {
    use data::model::components::combat::Intent;
    let (mut world, ..) = admin_world();
    add_test_npc(&mut world, NPC_OID, 35063, "Artefact", 80, 30, 0, 0);
    let _gm = ingame_player_access(&mut world, 2, 3002, 100);
    world.cfg.npc.alt_attackable_npcs = true;

    set_target(&mut world, 2, 3002, Some(NPC_OID));
    handle_attack_request(&mut world, 2, &attack_request_body(NPC_OID));
    assert!(!world.objects.has_component::<Intent>(&3002));
}

#[test]
fn a_miss_leaves_the_target_out_of_combat_stance() {
    use data::model::components::combat::AttackState;
    let (mut world, _db, _l) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b = ingame_caster(&mut world, 2, 3002, 30, 0);
    world.objects.add_components(&3002, AttackState::default());
    combat::handle_attack_hit(&mut world, 3001, 3002, 0, true, false, 0);
    assert!(!combat::has_attack_stance(&world, 3002), "a miss");
    combat::handle_attack_hit(&mut world, 3001, 3002, 10, false, false, 0);
    assert!(combat::has_attack_stance(&world, 3002), "a landed hit");
}
