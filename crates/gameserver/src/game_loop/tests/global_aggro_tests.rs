use super::*;

const PLAYER: i32 = 3001;
const MOB: i32 = NPC_OID;
const MOB_ID: i32 = 45100;

/// The hate is seeded with no damage: a damage tally would arm the 1-in-500
/// "forget attackers" roll and make the test flaky.
fn mob_hating_player(world: &mut World, hate: f64) {
    add_test_npc(world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    add_hate(world, MOB, PLAYER, hate, 0.0);
}

fn aim_at_player(world: &mut World) {
    world.comp_mut::<NpcAi>(MOB).target = PLAYER;
}

fn global_aggro(world: &World) -> i32 {
    world.comp::<NpcAi>(MOB).global_aggro
}

/// A negative calm counter blocks acting on existing hate too, not only the
/// range scan.
#[test]
fn hate_already_carried_waits_for_the_calm_window_to_close() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    mob_hating_player(&mut world, 100.0);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_eq!(global_aggro(&world), -9, "the counter ticked one step");
    assert_eq!(
        intention(&world, MOB),
        NpcIntention::Active,
        "still calm: 100 hate does not out-vote a negative _globalAggro"
    );

    for _ in 0..10 {
        ai::npc_ai_tick(&mut world);
    }

    assert_eq!(global_aggro(&world), 0, "window closed");
    assert_eq!(
        intention(&world, MOB),
        NpcIntention::Attack,
        "engages once the spawn window is over"
    );
}

#[test]
fn a_calm_mob_still_drifts_back_towards_its_spawn() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    mob_hating_player(&mut world, 100.0);
    {
        let pos = world.position_mut(MOB);
        pos.x = 900;
    }
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);

    assert_ne!(intention(&world, MOB), NpcIntention::Attack, "still calm");
    assert!(
        world.objects.has_component::<Movement>(&MOB),
        "the idle branches still ran: it is walking home, not parked on its hate list"
    );
}

fn mob_after_the_player() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    mob_hating_player(&mut world, 100.0);
    aim_at_player(&mut world);
    drain(&mut rx);
    (world, rx)
}

#[test]
fn a_mob_whose_only_target_leaves_the_block_stands_down_for_25s() {
    let (mut world, _rx) = mob_after_the_player();

    world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap()
        .x = 3 * 2048 + 100;
    visibility::update_region(&mut world, PLAYER);

    assert_eq!(hate_count(&world, MOB), 0, "the target's entry is removed");
    assert_eq!(
        global_aggro(&world),
        -25,
        "dropped into the long calm window"
    );
    assert_eq!(
        intention(&world, MOB),
        NpcIntention::Active,
        "back to the scan"
    );
}

#[test]
fn a_logout_mid_fight_also_stands_the_mob_down() {
    let (mut world, _rx) = mob_after_the_player();

    visibility::on_leave_world(&mut world, PLAYER);

    assert_eq!(hate_count(&world, MOB), 0, "the target's entry is removed");
    assert_eq!(global_aggro(&world), -25, "stood down");
}

#[test]
fn a_second_attacker_on_the_list_keeps_the_mob_engaged() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    mob_hating_player(&mut world, 100.0);
    add_hate(&mut world, MOB, PLAYER + 1, 0.0, 5.0);
    aim_at_player(&mut world);
    drain(&mut rx);

    world.position_mut(PLAYER).x = 3 * 2048 + 100;
    visibility::update_region(&mut world, PLAYER);

    assert_eq!(
        hate_count(&world, MOB),
        1,
        "only the departed target is dropped"
    );
    assert_ne!(
        global_aggro(&world),
        -25,
        "no stand-down: the list is not empty"
    );
}

#[test]
fn a_grudge_seeded_across_the_map_is_not_a_forget() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 5 * 2048, 0);
    mob_hating_player(&mut world, 100.0);
    drain(&mut rx);

    world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap()
        .x = 6 * 2048;
    visibility::update_region(&mut world, PLAYER);

    assert_eq!(hate_count(&world, MOB), 1, "the seeded grudge survives");
    assert_ne!(global_aggro(&world), -25, "no spurious stand-down");
}

fn info_of(world: &World, npc: i32, attacker: i32) -> Option<(f64, f64)> {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .and_then(|a| a.0.get(&attacker))
        .map(|i| (i.hate, i.damage))
}

/// A hit's hate is damage * 100 / (level + 7) in whole numbers and at least 1;
/// an attacker's first blow adds 1 more.
#[test]
fn a_hits_hate_is_whole_numbers_and_never_zero() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 10.9, combat::DamageHit::SKILL);
    assert_eq!(
        info_of(&world, MOB, PLAYER),
        Some((38.0, 10.0)),
        "1 on first contact, then 1000 / 27 = 37"
    );
    combat::npc_receive_damage(&mut world, MOB, PLAYER, 0.2, combat::DamageHit::SKILL);
    assert_eq!(
        info_of(&world, MOB, PLAYER),
        Some((39.0, 10.0)),
        "a 0 hate blow adds 1, and no second first-contact 1"
    );
}

#[test]
fn a_merchant_takes_no_damage_and_no_hate() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let merchant = NPC_OID + 1;
    add_test_npc(&mut world, merchant, MOB_ID + 1, "Merchant", 20, 100, 0, 0);
    let hp = world.vitals(merchant).cur_hp;

    combat::apply_physical_damage(
        &mut world,
        PLAYER,
        merchant,
        10_000.0,
        combat::DamageHit::default(),
    );
    let v = world.vitals(merchant);
    assert!(!v.dead);
    assert_eq!(v.cur_hp, hp);
    assert_eq!(
        info_of(&world, merchant, PLAYER),
        None,
        "no hate list entry"
    );
}

#[test]
fn a_players_totem_hands_its_hate_to_the_player() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    let totem = NPC_OID + 2;
    let mut t = data::npc_data::default_template(MOB_ID + 2);
    t.type_name = "EffectPoint".into();
    t.targetable = false;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, totem, MOB_ID + 2, "EffectPoint", 1, 50, 0, 0);
    world.objects.add_components(
        &totem,
        data::model::components::summons::SummonerRef(PLAYER),
    );

    combat::npc_receive_damage(&mut world, MOB, totem, 27.0, combat::DamageHit::SKILL);
    // 2700 / (20 + 7) = 100, plus 1 for an attacker not yet on the list.
    assert_eq!(info_of(&world, MOB, PLAYER), Some((101.0, 27.0)));
    assert_eq!(info_of(&world, MOB, totem), None, "the totem holds nothing");
}

#[test]
fn an_invulnerable_target_is_struck_off_when_weighed() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    mob_hating_player(&mut world, 100.0);
    world.objects.add_components(
        &PLAYER,
        AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    drain(&mut rx);

    for _ in 0..11 {
        ai::npc_ai_tick(&mut world);
    }
    assert_eq!(hate_count(&world, MOB), 0, "struck off");
    assert_eq!(intention(&world, MOB), NpcIntention::Active);
}
