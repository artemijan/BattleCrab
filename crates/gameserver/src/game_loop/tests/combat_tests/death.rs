use super::*;

/// The hit lands 11 ticks after the swing (timeToHit = 1666 * 0.644, about 1073
/// ms).
#[test]
fn a_swing_draws_the_stance_and_lands_with_the_formula_damage() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 7;
    spawn_monster(&mut world, npc_oid, 30, 0, 5000);

    let packets = swing_at(&mut world, &mut a_rx, npc_oid);
    assert!(
        has_opcode(&packets, server_packets::opcodes::ATTACK),
        "Attack broadcast"
    );
    assert!(
        has_opcode(&packets, server_packets::opcodes::AUTO_ATTACK_START),
        "combat stance"
    );
    advance_world(&mut world, 10);
    assert_eq!(hp(&world, npc_oid), 5000.0, "not landed yet");
    advance_world(&mut world, 2);

    let expected = formulas::physical::calc_auto_attack_damage(
        pcs(&world, 3001).p_atk,
        1.0,
        model::movement::Position::Back,
        40.0 * (5.0 + 89.0) / 100.0,
        false,
        formulas::physical::CritDamage::default(),
        false,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    let lost = 5000.0 - hp(&world, npc_oid);
    assert!(
        (lost - expected).abs() <= 1.0,
        "lost {lost}, expected {expected}"
    );
}

fn swing_at(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
) -> Vec<Vec<u8>> {
    handle_action(world, 1, &action_body(npc_oid, 0));
    drain(rx);
    // Swing rolls: miss, crit, damage delta; on landing the target-break roll,
    // then for a kill the drop's level-gap and chance rolls.
    world.force_rolls([0, 99, 10]);
    handle_attack_request(world, 1, &attack_request_body(npc_oid));
    world.force_rolls([50, 0, 0]);
    drain(rx)
}

#[track_caller]
fn kill_in_one_swing(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    let npc_oid = NPC_OID + 7;
    spawn_monster(world, npc_oid, 30, 0, 100);
    swing_at(world, rx, npc_oid);
    advance_world(world, 12);
    assert!(nvit(world, npc_oid).dead);
    npc_oid
}

#[test]
fn a_kill_pays_xp_sp_a_level_and_the_loot() {
    use server_packets::sm_ids;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    // The table puts level 5 at 4000 exp and level 6 at 5000.
    world.player_mut(3001).exp = 4500;
    let npc_oid = kill_in_one_swing(&mut world, &mut a_rx);

    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::DIE, npc_oid)),
        "Die broadcast for the monster"
    );
    let p = world.player(3001);
    assert_eq!((p.exp, p.level, p.sp), (6500, 6, 100));
    let cp = pcp(&world, 3001);
    assert_eq!(cp.cur_cp, f64::from(cp.max_cp), "level-up refills CP");
    for (what, id) in [
        (
            "XP/SP",
            sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4,
        ),
        ("level-up", sm_ids::YOUR_LEVEL_HAS_INCREASED),
        ("obtained adena", sm_ids::YOU_HAVE_OBTAINED_S1_ADENA),
    ] {
        assert!(has_sm(&packets, id), "{what} message");
    }
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SOCIAL_ACTION
                && i32::from_le_bytes(p[5..9].try_into().unwrap())
                    == server_packets::SOCIAL_ACTION_LEVEL_UP),
        "level-up flourish"
    );
    // The client moves newly unlocked skills to learnable only on a fresh
    // `AcquireSkillList`.
    assert!(
        has_opcode(&packets, server_packets::opcodes::ACQUIRE_SKILL_LIST),
        "learnable skill list after the level-up"
    );
    assert_eq!(count_of_item(&world, 3001, 57), 5, "looted adena");
    // An `InventoryUpdate` never goes alone: the adena counter and weight bar
    // are sent with it.
    assert!(has_opcode(&packets, 0x21), "auto-loot InventoryUpdate");
    assert!(got(&packets, 0x13E), "ExAdenaInvenCount");
    assert!(got(&packets, 0x166), "ExUserInfoInvenWeight");
}

#[test]
fn a_killed_monster_decays_for_good_without_a_respawn_time() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = kill_in_one_swing(&mut world, &mut a_rx);

    advance_world(&mut world, 1);
    assert!(!world.objects.has_component::<Intent>(&3001));
    drain(&mut a_rx);

    advance_world(&mut world, 20);
    assert!(!world.objects.has_component::<model::npc::Npc>(&npc_oid));
    assert!(
        has_opcode(&drain(&mut a_rx), server_packets::opcodes::DELETE_OBJECT),
        "corpse DeleteObject"
    );
    assert!(
        world.scheduler.is_empty(),
        "no respawn for a respawn-less spawn line"
    );
}

#[test]
fn decaying_mob_sends_target_unselected_to_all_holders() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 20, 0);
    let npc_oid = NPC_OID + 11;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 40, 0, 0);

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    handle_action(&mut world, 2, &action_body(npc_oid, 0));
    assert_eq!(world.comp::<TargetRef>(3001).0, Some(npc_oid));
    assert_eq!(world.comp::<TargetRef>(3002).0, Some(npc_oid));
    drain(&mut a_rx);
    drain(&mut b_rx);

    npc::death::npc_do_die(&mut world, npc_oid, 3001);
    let got_unselect = |packets: &[Vec<u8>], player_oid: i32| {
        packets
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::TARGET_UNSELECTED, player_oid))
    };
    assert!(
        !got_unselect(&drain(&mut a_rx), 3001),
        "no TargetUnselected at death"
    );
    assert!(
        !got_unselect(&drain(&mut b_rx), 3002),
        "no TargetUnselected at death"
    );
    assert_eq!(
        world.comp::<TargetRef>(3001).0,
        Some(npc_oid),
        "corpse stays selected while it lasts (for sweep/loot)"
    );
    assert_eq!(world.comp::<TargetRef>(3002).0, Some(npc_oid));

    // `TargetUnselected` carries the deselecting player's own id.
    npc::death::handle_npc_decay(&mut world, npc_oid);
    assert!(
        got_unselect(&drain(&mut a_rx), 3001),
        "killer's ring clears at decay"
    );
    assert!(
        got_unselect(&drain(&mut b_rx), 3002),
        "onlooker's ring clears at decay"
    );
    assert_eq!(world.comp::<TargetRef>(3001).0, None);
    assert_eq!(world.comp::<TargetRef>(3002).0, None);
}

#[test]
fn player_death_penalty_and_revive_to_village() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    with_town_at(&mut world, 0, (1000, 1000, 7));
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    {
        let p = world.player_mut(3001);
        p.exp = 4500;
        p.level = 5;
    }
    world.vitals_mut(3001).cur_hp = 1.0;
    world.comp_mut::<PlayerVitals>(3001).cur_cp = 0.0;
    let npc_oid = NPC_OID + 10;
    spawn_monster(&mut world, npc_oid, 30, 0, 5000);
    combat::npc_receive_damage(&mut world, npc_oid, 3001, 10.0, combat::DamageHit::SKILL);
    drain(&mut a_rx);

    world.force_rolls([0, 99, 10]);
    advance_world(&mut world, 30);

    let p = pvit(&world, 3001);
    assert!(p.dead);
    assert_eq!(p.cur_hp, 0.0);
    // The death penalty is 1% (the empty table's default) of the 1000 XP level.
    assert_eq!(world.player(3001).exp, 4490);
    let packets = drain(&mut a_rx);
    let die = packets
        .iter()
        .find(|p| is_for(p, server_packets::opcodes::DIE, 3001))
        .expect("player Die packet");
    assert_eq!(
        i32::from_le_bytes(die[5..9].try_into().unwrap()),
        1,
        "to-village enabled"
    );
    assert!(
        has_sm(
            &packets,
            server_packets::sm_ids::YOUR_XP_HAS_DECREASED_BY_S1
        ),
        "XP-loss message"
    );

    world.force_roll(0);
    assert_eq!(
        restart_at(&mut world, 0),
        (1000, 1000, 12),
        "respawn point z lifted by 5 (teleToLocation)"
    );
    let p = &world.player(3001);
    // A pending revive raises the corpse where it lay, at 65% HP, and `Revive`
    // goes out before the teleport.
    assert!(p.teleporting && !p.pending_revive && !pvit(&world, 3001).dead);
    let v = pvit(&world, 3001);
    assert_eq!(v.cur_hp, f64::from(v.max_hp) * 0.65);
    let packets = drain(&mut a_rx);
    let revive = packets
        .iter()
        .position(|p| p[0] == server_packets::opcodes::REVIVE)
        .expect("Revive");
    let teleport = packets
        .iter()
        .position(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION)
        .expect("TeleportToLocation");
    assert!(revive < teleport, "revived before the teleport");

    on_packet(&mut world, 1, &[cp::opcodes::APPEARING]);
    let p = &world.player(3001);
    assert!(!pvit(&world, 3001).dead && !p.teleporting && !p.pending_revive);
}

#[test]
fn a_revive_during_a_teleport_waits_for_the_landing() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    assert!(!game_loop::death::do_revive(&mut world, 3001), "alive");
    world.vitals_mut(3001).dead = true;
    world.player_mut(3001).teleporting = true;
    assert!(!game_loop::death::do_revive(&mut world, 3001));
    let p = world.player(3001);
    assert!(p.pending_revive && pvit(&world, 3001).dead, "deferred");
    on_packet(&mut world, 1, &[cp::opcodes::APPEARING]);
    assert!(!pvit(&world, 3001).dead, "the landing revives");
}

#[test]
fn a_feather_of_blessing_resurrects_in_place() {
    const FEATHER: i32 = 10649;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let _rx = ingame_caster(&mut world, 1, 3001, 500, 600);
    world.vitals_mut(3001).dead = true;
    {
        let p = world.player_mut(3001);
        p.level = 5;
        p.exp = 4000;
        p.lost_exp_on_death = 250;
    }
    let restart_fixed = int_body(5);

    assert!(!game_loop::combat::death::die_options(&world, 3001).use_feather);
    handle_request_restart_point(&mut world, 1, &restart_fixed);
    assert!(pvit(&world, 3001).dead);

    give_item(&mut world, 3001, 0x5400_0001, FEATHER, 1);
    assert!(game_loop::combat::death::die_options(&world, 3001).use_feather);
    handle_request_restart_point(&mut world, 1, &restart_fixed);

    assert!(!pvit(&world, 3001).dead, "risen");
    let pos = world.position(3001);
    assert_eq!((pos.x, pos.y), (500, 600), "where they fell");
    let p = world.player(3001);
    assert_eq!(p.exp, 4250, "all the lost XP is back");
    assert!(!p.teleporting);
    let feathers = world.bag(3001).count_of(FEATHER);
    assert_eq!(feathers, 0, "the feather is spent");
}

#[test]
fn dead_monster_decays_and_respawns() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    add_spawn_point(&mut world, 40001, (30, 0), 3);
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = game_loop::npc::spawn::spawn_one(&mut world, 0, 0, 0).expect("spawned");
    world.comp_mut::<TargetRef>(3001).0 = Some(npc_oid);
    drain(&mut a_rx);

    // 999_999 makes the drop's level-gap roll fail, so no loot.
    world.force_roll(999_999);
    combat::npc_receive_damage(
        &mut world,
        npc_oid,
        3001,
        1_000_000.0,
        combat::DamageHit::SKILL,
    );
    assert!(nvit(&world, npc_oid).dead);

    advance_world(&mut world, 21);
    assert!(!world.objects.has_component::<model::npc::Npc>(&npc_oid));
    assert_eq!(world.comp::<TargetRef>(3001).0, None);
    let packets = drain(&mut a_rx);
    assert!(has_opcode(&packets, server_packets::opcodes::DELETE_OBJECT));

    // A respawn brings back the same object.
    advance_world(&mut world, 31);
    let respawned_oid = *npcs_of(&mut world, 40001).first().expect("respawned");
    assert_eq!(respawned_oid, npc_oid, "the respawn keeps the object id");
    let rpos = world.position(respawned_oid);
    assert_eq!((rpos.x, rpos.y, rpos.z), (30, 0, 0));
    assert!(!nvit(&world, respawned_oid).dead);
    let packets = drain(&mut a_rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::NPC_INFO),
        "respawn announced with NpcInfo"
    );
}

fn charcoal_spoil_mob(world: &mut World) -> i32 {
    add_quest_items(world, &[(1871, "Charcoal", false)]);
    let mut t = data::npc_data::default_template(40777);
    t.type_name = "Monster".into();
    t.level = 5;
    t.base_hp_max = 100.0;
    t.base_mp_max = 30.0;
    t.corpse_time = Some(10);
    t.drop_list_spoil.push(data::npc_data::DropHolder {
        item_id: 1871,
        min: 3,
        max: 3,
        chance: 100.0,
        lucky: false,
    });
    world.data.npc_data.insert_for_test(t);
    let npc_oid = NPC_OID + 77;
    add_test_npc(world, npc_oid, 40777, "Monster", 5, 10, 0, 0);
    npc_oid
}

fn plunder_skill() -> Skill {
    Skill {
        id: 45281,
        target_type: TargetType::EnemyOnly,
        magic_level: 10,
        effect_point: -1,
        cast_range: 400,
        effect_range: 400,
        effects: vec![model::skill::effects::SkillEffect::Plunder],
        ..Default::default()
    }
}

#[test]
fn spoil_death_and_sweep_hands_loot_then_consumes_corpse() {
    use crate::game_loop::npc;
    use model::skill::Skill;
    use model::skill::effects::SkillEffect;
    use model::skill::target::TargetType;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    let npc_oid = charcoal_spoil_mob(&mut world);

    let make = |id: i32, target_type, magic_level, effects| Skill {
        id,
        target_type,
        magic_level,
        effect_point: -1,
        cast_range: 400,
        effect_range: 400,
        effects,
        ..Default::default()
    };
    let spoil = make(254, TargetType::EnemyOnly, 10, vec![SkillEffect::Spoil]);
    let sweeper = make(
        42,
        TargetType::NpcBody,
        0,
        vec![SkillEffect::Sweeper, SkillEffect::ConsumeBody],
    );

    effects::apply_skill_effects(&mut world, 3001, npc_oid, &spoil);
    assert_eq!(
        world.comp::<model::npc::Npc>(npc_oid).spoiler_object_id,
        3001,
        "Spoil set the spoiler to the caster"
    );

    npc::death::npc_do_die(&mut world, npc_oid, 3001);
    assert_eq!(
        world
            .comp::<model::npc::Npc>(npc_oid)
            .sweep_items
            .as_deref(),
        Some([(1871, 3)].as_slice()),
        "death rolled the guaranteed spoil item into sweep loot"
    );

    // `ConsumeBody` takes only the caster's selected corpse.
    world
        .objects
        .add_components(&3001, model::components::combat::TargetRef(Some(npc_oid)));
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &sweeper);
    assert_eq!(
        world.bag(3001).count_of(1871),
        3,
        "sweep loot handed to the sweeper"
    );
    assert!(
        !world.objects.has_component::<model::npc::Npc>(&npc_oid),
        "ConsumeBody decayed the corpse immediately"
    );
}

#[test]
fn plunder_sweeps_a_live_mob_once() {
    use crate::game_loop::npc;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = charcoal_spoil_mob(&mut world);
    world.cfg.rates.lucky_chance_multiplier = 0.0;
    let plunder = plunder_skill();
    let charcoal = |world: &World| world.bag(3001).count_of(1871);

    effects::apply_skill_effects(&mut world, 3001, npc_oid, &plunder);
    assert_eq!(charcoal(&world), 3);
    let mob = world.comp::<model::npc::Npc>(npc_oid);
    assert_eq!((mob.spoiler_object_id, mob.plundered), (3001, true));
    assert!(mob.sweep_items.is_none());

    drain(&mut rx);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &plunder);
    assert_eq!(charcoal(&world), 3);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::PLUNDER_SKILL_HAS_BEEN_ALREADY_USED_ON_THIS_TARGET
    ));

    npc::death::npc_do_die(&mut world, npc_oid, 3001);
    assert!(
        world.comp::<model::npc::Npc>(npc_oid).sweep_items.is_none(),
        "a plundered mob's death rolls no sweep"
    );
}

#[test]
fn a_lucky_plunder_doubles_the_loot() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = charcoal_spoil_mob(&mut world);
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(18103, 1).unwrap().clone());
    world.cfg.rates.lucky_chance_multiplier = 1.0e9;
    let plunder = plunder_skill();
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &plunder);
    assert_eq!(world.bag(3001).count_of(1871), 6);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::LADY_LUCK_SMILES_UPON_YOU
    ));
}

#[test]
fn a_lucky_line_drops_only_when_lady_luck_smiles() {
    use data::npc_data::DropHolder;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(18103, 1).unwrap().clone());
    let mut t = data::npc_data::default_template(40778);
    t.type_name = "Monster".into();
    t.level = 1;
    t.drop_list_death = vec![DropHolder {
        item_id: 39629,
        min: 1,
        max: 1,
        chance: 100.0,
        lucky: true,
    }];
    let rolled = |world: &mut World| crate::game_loop::death::roll_drops(world, &t, 3001, false);

    world.cfg.rates.lucky_chance_multiplier = 0.0;
    assert!(rolled(&mut world).is_empty(), "no luck, no pocket");

    world.cfg.rates.lucky_chance_multiplier = 1.0e9;
    assert_eq!(rolled(&mut world), vec![(39629, 1)]);
}

#[test]
fn level_up_refills_hp_mp_and_cp() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    {
        let v = world.vitals_mut(3001);
        v.cur_hp = 10.0;
        v.cur_mp = 5.0;
    }
    world.comp_mut::<PlayerVitals>(3001).cur_cp = 1.0;
    let level = world.player(3001).level;
    crate::game_loop::combat::death::add_level(&mut world, 3001, level, level + 1);
    let v = pvit(&world, 3001);
    assert_eq!(
        (v.cur_hp, v.cur_mp),
        (f64::from(v.max_hp), f64::from(v.max_mp))
    );
    let cp = pcp(&world, 3001);
    assert_eq!(cp.cur_cp, f64::from(cp.max_cp));
}

#[test]
fn a_dying_monster_drops_its_effects() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 31;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 30);
    world.objects.add_components(
        &npc_oid,
        data::model::components::skills::Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: 4047,
            ..test_buff()
        }]),
    );
    game_loop::npc::death::npc_do_die(&mut world, npc_oid, 3001);
    assert!(
        world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&npc_oid)
            .is_none_or(|b| b.0.is_empty()),
        "the corpse keeps no effect"
    );
}
