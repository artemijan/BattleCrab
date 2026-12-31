use super::*;

#[test]
fn summoning_spawns_a_servitor_owned_by_the_caster() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 100, 200);

    // The summon's spawn offset rolls -100..100 on x, then on y.
    world.force_rolls([150, 30]);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).expect("summoned");

    let link = world.comp::<ServitorOf>(oid);
    assert_eq!(link.owner_object_id, OWNER);
    assert_eq!(
        link.reference_skill, 283,
        "remembers the skill that summoned it"
    );

    let pos = world.position(oid);
    assert_eq!(
        (pos.x, pos.y),
        (100 + 50, 200 - 70),
        "spawns up to 100 units off its owner, by the world's dice"
    );

    let v = world.vitals(oid);
    assert_eq!(v.cur_hp, f64::from(v.max_hp), "full HP");
    assert_eq!(v.cur_mp, f64::from(v.max_mp), "full MP");

    assert_eq!(
        first_servitor(&world, OWNER),
        Some(oid),
        "found by owner lookup"
    );
}

#[test]
fn resummoning_replaces_rather_than_stacks() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);

    let first = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let second = summon_servitor(&mut world, OWNER, PANTHER + 1, 283, 1200, 0, 0).unwrap();

    assert_ne!(first, second, "a genuinely new entity");
    assert!(
        world.objects.get_component::<ServitorOf>(&first).is_none(),
        "the first one is gone"
    );
    assert_eq!(
        first_servitor(&world, OWNER),
        Some(second),
        "only the newest remains"
    );
}

#[test]
fn unsummoning_removes_the_servitor_and_its_party_window_row() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let rows = |world: &World| {
        crate::game_loop::party::member_view(world, OWNER)
            .unwrap()
            .summons
    };
    assert!(rows(&world).is_empty(), "no summon, no rows");

    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    assert_eq!(first_servitor(&world, OWNER), Some(oid));
    let shown = rows(&world);
    assert_eq!(shown.len(), 1, "the servitor shows up in the party window");
    assert_eq!(shown[0].summon_type, 1, "1 = servitor");
    assert!(
        shown[0].max_hp > 0,
        "and carries real vitals for the HP bar"
    );

    assert_eq!(unsummon(&mut world, oid), Some(oid));
    assert_eq!(first_servitor(&world, OWNER), None, "link cleared");
    assert!(
        world.objects.get_component::<Vitals>(&oid).is_none(),
        "the entity is despawned"
    );
    assert!(rows(&world).is_empty(), "and the row goes with it");
}

#[test]
fn unsummoning_nothing_is_harmless() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    assert_eq!(unsummon(&mut world, OWNER), None);
}

#[test]
fn an_npc_cannot_summon() {
    let (mut world, _db, _l) = servitor_world();
    add_test_npc(&mut world, NPC_OID, PANTHER, "Monster", 20, 0, 0, 0);
    assert_eq!(
        summon_servitor(&mut world, NPC_OID, PANTHER, 283, 1200, 0, 0),
        None
    );
}

#[test]
fn an_idle_servitor_trails_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    assert!(
        world.comp::<ServitorOf>(oid).following,
        "follows by default"
    );

    world.position_mut(OWNER).x = 900;
    servitor_follow_tick(&mut world, oid);

    let m = world.objects.get_component::<Movement>(&oid);
    assert!(m.is_some(), "the servitor set off after its owner");
}

fn follows_to(world: &mut World, servitor: i32, x: i32) -> bool {
    world.position_mut(OWNER).x = x;
    servitor_follow_tick(world, servitor);
    world.objects.has_component::<Movement>(&servitor)
}

#[test]
fn a_servitor_already_close_does_not_move() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    // Spawned on the owner: the ±100 spawn offset rolls 0 and 0.
    world.force_rolls([100, 100]);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert!(!follows_to(&mut world, oid, 40), "no pointless walk");
}

#[test]
fn hold_toggles_following() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert_eq!(
        summon_toggle_follow(&mut world, oid),
        Some(false),
        "now holding"
    );
    world.position_mut(OWNER).x = 900;
    servitor_follow_tick(&mut world, oid);
    assert!(
        world.objects.get_component::<Movement>(&oid).is_none(),
        "a holding servitor ignores its owner walking off"
    );

    assert_eq!(
        summon_toggle_follow(&mut world, oid),
        Some(true),
        "and back to following"
    );
    servitor_follow_tick(&mut world, oid);
    assert!(world.objects.get_component::<Movement>(&oid).is_some());
}

#[test]
fn an_ordered_attack_targets_the_owners_target() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    assert!(
        summon_attack(&mut world, oid, FOE),
        "the order was accepted"
    );

    assert!(hate_on(&world, oid, FOE) > 0.0, "the target is now hated");
    assert_eq!(world.comp::<NpcAi>(oid).intention, NpcIntention::Attack);
    assert!(
        !world.comp::<ServitorOf>(oid).following,
        "and it stops trailing, or it would drift home between swings"
    );
}

#[test]
fn a_far_target_is_refused_and_the_servitor_keeps_following() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 9_000, 0, 0);

    assert!(
        !summon_attack_order(&mut world, oid, FOE, false, OWNER),
        "refused"
    );
    assert!(
        world.comp::<ServitorOf>(oid).following,
        "falls back to following"
    );
    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .map(|a| a.0.len()),
        Some(0),
        "and never took the target"
    );
}

#[test]
fn stop_cancels_the_attack_and_resumes_following() {
    let (mut world, oid) = servitor_on_the_attack();

    assert!(summon_stop(&mut world, oid));
    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .map(|a| a.0.len()),
        Some(0)
    );
    assert_eq!(world.comp::<NpcAi>(oid).intention, NpcIntention::Active);
    assert!(
        world.comp::<ServitorOf>(oid).following,
        "back to trailing its owner"
    );
}

#[test]
fn a_servitor_does_not_pick_its_own_fights() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 50, 0, 0);

    advance_world(&mut world, 200);

    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .map(|a| a.0.len()),
        Some(0),
        "no unbidden aggro"
    );
}

#[test]
fn other_players_are_sent_summon_info_and_the_owner_is_not() {
    let (mut world, [mut owner_rx, mut other_rx]) = owner_and_bystander();

    summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let owner_ops: Vec<u8> = drain(&mut owner_rx)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();
    let other_ops: Vec<u8> = drain(&mut other_rx)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();

    assert!(
        owner_ops.contains(&server_packets::opcodes::PET_INFO),
        "owner gets PetInfo: {owner_ops:?}"
    );
    assert!(
        !owner_ops.contains(&server_packets::opcodes::SUMMON_INFO),
        "and not the bystander packet as well"
    );
    assert!(
        other_ops.contains(&server_packets::opcodes::SUMMON_INFO),
        "others get SummonInfo: {other_ops:?}"
    );
    assert!(
        !other_ops.contains(&server_packets::opcodes::PET_INFO),
        "and never the owner-only one"
    );
}

#[test]
fn summon_info_carries_the_owners_name() {
    let (mut world, _db, _l) = servitor_world();
    let _owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut other_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut other_rx);

    summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let owner_name = world.player(OWNER).name.clone();
    let pkt = drain(&mut other_rx)
        .into_iter()
        .find(|p| p.first() == Some(&server_packets::opcodes::SUMMON_INFO))
        .expect("SummonInfo sent");
    let wide: Vec<u8> = owner_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(
        pkt.windows(wide.len()).any(|w| w == wide),
        "the owner's name appears in the packet"
    );
}

#[test]
fn a_servitor_entering_view_is_introduced_as_a_summon() {
    let (mut world, _db, _l) = servitor_world();
    let _owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let mut late_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut late_rx);
    visibility::on_enter_world(&world, 2, OWNER + 1);

    let ops: Vec<u8> = drain(&mut late_rx)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();
    assert!(
        ops.contains(&server_packets::opcodes::SUMMON_INFO),
        "introduced as a summon: {ops:?}"
    );
}

#[test]
fn the_upkeep_item_is_consumed_when_due() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let gemstone = 2131;
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&OWNER)
            .unwrap()
            .add_item(&data.item_data, 7_000_001, gemstone, 5);
    }
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, gemstone, 1).unwrap();

    world.tick = world.comp::<ServitorOf>(oid).next_consume_tick;
    handle_life_tick(&mut world, oid);

    assert_eq!(
        count_of_item(&world, OWNER, gemstone),
        4,
        "one gemstone paid"
    );
    assert_eq!(first_servitor(&world, OWNER), Some(oid), "and it stays out");
}

#[test]
fn running_out_of_the_upkeep_item_dismisses_the_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let gemstone = 2131;
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, gemstone, 1).unwrap();

    world.tick = world.comp::<ServitorOf>(oid).next_consume_tick;
    handle_life_tick(&mut world, oid);

    assert_eq!(
        first_servitor(&world, OWNER),
        None,
        "dismissed for non-payment"
    );
}

#[test]
fn a_stranded_servitor_is_leashed_back_to_following() {
    let (mut world, oid) = servitor_on_the_attack();
    assert!(
        !world.comp::<ServitorOf>(oid).following,
        "off following, mid-order"
    );

    world.position_mut(OWNER).x = 50_000;
    handle_life_tick(&mut world, oid);

    assert!(
        world.comp::<ServitorOf>(oid).following,
        "leashed back into follow"
    );
}

#[test]
fn logging_out_takes_the_servitor_with_you() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    on_owner_leave_world(&mut world, OWNER);

    assert_eq!(
        first_servitor(&world, OWNER),
        None,
        "no ownerless NPC left behind"
    );
    assert!(
        world.objects.get_component::<Vitals>(&oid).is_none(),
        "despawned"
    );
}

#[test]
fn a_dead_servitor_stops_ticking() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 60, 0, 0).unwrap();
    world.vitals_mut(oid).dead = true;

    world.tick += 100_000;
    handle_life_tick(&mut world, oid);
    assert!(
        world.objects.get_component::<ServitorOf>(&oid).is_some(),
        "left for the death path to clean up"
    );
}

const BETRAY: i32 = 9420;

fn betray(world: &mut World, servitor: i32) {
    let caster = OWNER + 1;
    let _ = ingame_player(world, CID + 1, caster, 30, 0, 0);
    let skill = Skill {
        id: BETRAY,
        level: 1,
        target_type: TargetType::EnemyOnly,
        abnormal_time: 1200,
        abnormal_type: "BETRAY".into(),
        effects: vec![SkillEffect::Betray],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_skill_effects(world, caster, servitor, &skill);
}

#[test]
fn betray_turns_a_servitor_against_its_owner_and_it_stops_obeying() {
    let (mut world, _db, _l) = servitor_world();
    let mut out = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 80, 0, 0);
    let betrayed_bit = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        let info = drain(rx)
            .into_iter()
            .rfind(|p| p[0] == server_packets::opcodes::PET_INFO)
            .expect("PetSummonInfo");
        info.last().unwrap() & 0x01
    };
    assert_eq!(betrayed_bit(&mut out), 0, "loyal when summoned");

    assert!(
        summon_attack(&mut world, servitor, FOE),
        "an unbetrayed servitor takes orders"
    );

    betray(&mut world, servitor);

    assert_ne!(
        abnormal::flags_of(&world, servitor) & model::skill::effect_flag::BETRAYED,
        0,
        "the BETRAYED flag lands"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&servitor)
            .map(|ai| ai.intention),
        Some(NpcIntention::Attack),
        "and it has turned on someone"
    );
    assert!(
        hate_on(&world, servitor, OWNER) > 0.0,
        "specifically its own owner"
    );
    drain(&mut out);
    crate::game_loop::servitor::send_pet_info(
        &world,
        OWNER,
        servitor,
        crate::game_loop::servitor::PetInfoKind::Default,
    );
    assert_eq!(betrayed_bit(&mut out), 1, "marked as attackable");
    // The fixture world ships no action data: without the row the refusal would
    // be "no handler found", not "the servitor is unresponsive".
    world.data.action_data.insert_row_for_test(
        crate::game_loop::client::actions::action::SERVITOR_STOP,
        "ServitorStop",
        0,
    );
    crate::game_loop::client::actions::handle_request_action_use(
        &mut world,
        CID,
        &action_use_body(crate::game_loop::client::actions::action::SERVITOR_STOP),
    );
    let pkts = drain(&mut out);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS
        ),
        "a betrayed servitor refuses its owner's commands"
    );
}

#[test]
fn a_servitor_lets_go_of_its_owner_when_betrayal_ends() {
    let (mut world, _db, _l) = servitor_world();
    let _out = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    betray(&mut world, servitor);
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&servitor)
            .map(|ai| ai.intention),
        Some(NpcIntention::Attack)
    );

    effects::handle_buff_expire(&mut world, servitor, BETRAY);
    assert_ne!(
        world
            .objects
            .get_component::<NpcAi>(&servitor)
            .map(|ai| ai.intention),
        Some(NpcIntention::Attack),
        "the servitor stops attacking"
    );
    assert_eq!(
        hate_on(&world, servitor, OWNER),
        0.0,
        "and forgets its owner"
    );
}

#[test]
fn a_summon_fights_back_only_in_the_defending_stance() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    hit_summon(&mut world, oid, FOE);
    assert_eq!(hate_on(&world, oid, FOE), 0.0, "passive: no hate is taken");
    assert_ne!(
        intention(&world, oid),
        NpcIntention::Attack,
        "and it does not switch to attacking"
    );
    assert!(
        world.comp::<AggroList>(oid).0[&FOE].damage > 0.0,
        "but the damage is recorded"
    );

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 2, false, false);
    assert!(world.comp::<ServitorOf>(oid).defending, "the stance is set");
    hit_summon(&mut world, oid, OWNER);
    assert_eq!(hate_on(&world, oid, OWNER), 0.0, "its master is exempt");
    hit_summon(&mut world, oid, FOE);
    assert!(hate_on(&world, oid, FOE) > 0.0, "it takes the attacker");
    assert_eq!(intention(&world, oid), NpcIntention::Attack);

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 1, false, false);
    assert!(!world.comp::<ServitorOf>(oid).defending);
}

/// Upkeep is due every 240 s, a siege weapon's every 60 s, unless the skill
/// sets `consumeItemInterval`.
#[test]
fn a_siege_weapon_pays_its_upkeep_four_times_as_often() {
    use data::enums::Race;
    use data::model::components::summons::ServitorOf;

    const GOLEM: i32 = 14737;
    const GEMSTONE: i32 = 2131;

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);

    for (npc_id, race) in [(GOLEM, Some(Race::SiegeWeapon as i32)), (PANTHER, None)] {
        let mut t = world
            .data
            .npc_data
            .get(npc_id)
            .cloned()
            .unwrap_or_else(|| data::npc_data::default_template(npc_id));
        t.race = race;
        world.data.npc_data.insert_for_test(t);
    }

    let period = |world: &mut World, npc_id: i32| -> u64 {
        let oid = summon_servitor(world, OWNER, npc_id, 1, 1200, GEMSTONE, 1).expect("summoned");
        let next = world
            .objects
            .get_component::<ServitorOf>(&oid)
            .map(|l| l.next_consume_tick - world.tick)
            .expect("linked");
        crate::game_loop::servitor::unsummon(world, oid);
        next
    };

    // The countdown decrements before it checks, so the first payment comes one
    // 5 s step early: 55 s and 235 s.
    assert_eq!(period(&mut world, GOLEM), 55 * 10, "siege weapon: 55 s");
    assert_eq!(
        period(&mut world, PANTHER),
        235 * 10,
        "everything else: 235 s"
    );
}

const BYSTANDER: i32 = OWNER + 5;

fn servitor_on_the_attack() -> (World, i32) {
    let (mut world, _rx, servitor) = owner_with_servitor();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, servitor, FOE), "it obeys");
    (world, servitor)
}

fn is_following(world: &World, oid: i32) -> bool {
    world.comp::<ServitorOf>(oid).following
}

#[test]
fn an_attack_order_on_a_peaceful_player_needs_ctrl() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _other = ingame_player(&mut world, CID + 1, BYSTANDER, 100, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    drain(&mut rx);

    assert!(
        !summon_attack_order(&mut world, s, BYSTANDER, false, OWNER),
        "refused without Ctrl"
    );
    assert_eq!(hate_on(&world, s, BYSTANDER), 0.0);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::INVALID_TARGET
    ));
    assert!(
        world.objects.has_component::<SummonHold>(&s),
        "and it no longer trails its owner"
    );

    assert!(
        summon_attack_order(&mut world, s, BYSTANDER, true, OWNER),
        "Ctrl forces it"
    );
    assert!(hate_on(&world, s, BYSTANDER) > 0.0);
}

#[test]
fn a_summon_is_not_ordered_onto_its_owner_or_itself() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert!(!summon_attack_order(&mut world, s, OWNER, true, OWNER));
    assert!(!summon_attack_order(&mut world, s, s, true, OWNER));
    assert_eq!(hate_on(&world, s, OWNER), 0.0);
    assert_eq!(hate_on(&world, s, s), 0.0);
}

#[test]
fn a_passive_summon_ignores_the_attack_button() {
    const SIN_EATER: i32 = 12564;
    let (mut world, mut rx) = owner_world();
    register_summon(&mut world, SIN_EATER, "Servitor", 20, 400.0, 200.0);
    let s = summon_servitor(&mut world, OWNER, SIN_EATER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    drain(&mut rx);

    assert!(!summon_attack_order(&mut world, s, FOE, false, OWNER));
    assert_eq!(hate_on(&world, s, FOE), 0.0);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::ACTION_FAIL)),
        "ActionFailed, no message"
    );
}

#[test]
fn a_summon_returns_to_its_owner_when_its_target_dies() {
    let (mut world, s) = servitor_on_the_attack();
    assert!(!is_following(&world, s));

    mark_dead(&mut world, FOE);
    servitor_follow_tick(&mut world, s);

    assert_eq!(intention(&world, s), NpcIntention::Active);
    assert!(is_following(&world, s), "back to its owner");
}

#[test]
fn a_servitor_typed_summon_thinks_through_the_ai_pass() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER + 1, 283, 0, 0, 0).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<data::model::npc::Npc>(&s)
            .and_then(|n| n.template(&world.data))
            .map(|t| t.type_name.clone())
            .as_deref(),
        Some("Servitor")
    );
    add_test_npc(&mut world, FOE, 99_100, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, s, FOE));
    assert!(!is_following(&world, s));

    mark_dead(&mut world, FOE);
    advance_world(&mut world, 20);

    assert_eq!(intention(&world, s), NpcIntention::Active);
    assert!(is_following(&world, s), "back to its owner");
}

#[test]
fn a_summon_on_hold_stays_put_after_the_kill_and_after_stop() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert_eq!(summon_toggle_follow(&mut world, s), Some(false), "on Hold");
    assert!(summon_attack(&mut world, s, FOE));

    mark_dead(&mut world, FOE);
    servitor_follow_tick(&mut world, s);
    assert_eq!(intention(&world, s), NpcIntention::Active);
    assert!(!is_following(&world, s), "Hold outlives the fight");

    assert!(summon_stop(&mut world, s));
    assert!(!is_following(&world, s), "and Stop does not lift it");
}

#[test]
fn hold_pressed_mid_attack_only_flips_the_toggle() {
    let (mut world, s) = servitor_on_the_attack();

    assert_eq!(summon_toggle_follow(&mut world, s), Some(false));
    assert_eq!(
        intention(&world, s),
        NpcIntention::Attack,
        "the fight goes on"
    );
    assert!(hate_on(&world, s, FOE) > 0.0);

    mark_dead(&mut world, FOE);
    servitor_follow_tick(&mut world, s);
    assert!(!is_following(&world, s), "it holds where the fight ended");
}

#[test]
fn a_move_order_drops_the_attack_and_leaves_the_summon_on_hold() {
    let (mut world, s) = servitor_on_the_attack();
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMove", 0, false, false);

    assert_eq!(hate_on(&world, s, FOE), 0.0, "no longer attacking");
    assert_eq!(intention(&world, s), NpcIntention::Active);
    assert!(world.objects.has_component::<SummonHold>(&s));
    assert!(
        world.objects.get_component::<Movement>(&s).is_some(),
        "walking to the spot"
    );
}

#[test]
fn the_owners_death_calls_the_servitor_off() {
    let (mut world, s) = servitor_on_the_attack();

    crate::game_loop::death::player_do_die(&mut world, OWNER, FOE);

    assert_eq!(hate_on(&world, s, FOE), 0.0);
    assert_eq!(intention(&world, s), NpcIntention::Active);
}

#[test]
fn a_servitor_teleports_with_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    assert_eq!(summon_toggle_follow(&mut world, s), Some(false), "on Hold");

    crate::game_loop::death::teleport_player(&mut world, OWNER, 5_000, 5_000, 0);
    crate::game_loop::death::handle_appearing(&mut world, CID);

    let owner = *world.position(OWNER);
    let pos = *world.position(s);
    // The teleport puts it on the owner's z, snapped to geodata (none here) and
    // raised 5.
    assert_eq!((pos.x, pos.y, pos.z), (owner.x, owner.y, owner.z + 5));
    assert_eq!((pos.x, pos.y), (5_000, 5_000));
    assert!(is_following(&world, s));
    assert!(!world.objects.has_component::<SummonHold>(&s));
}

fn give_panther_targeted_skill(world: &mut World, skill_id: i32, cast_range: i32, mp: i32) {
    give_panther_skill(world, skill_id);
    world.data.skill_data.insert_for_test(Skill {
        id: skill_id,
        level: 1,
        target_type: TargetType::Target,
        cast_range,
        effect_range: cast_range + 500,
        mp_consume: mp,
        effects: vec![SkillEffect::Heal { power: 1.0 }],
        ..Default::default()
    });
}

fn servitor_with_skill(
    (skill_id, cast_range, mp): (i32, i32, i32),
    foe_x: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut rx) = owner_world();
    give_panther_targeted_skill(&mut world, skill_id, cast_range, mp);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, foe_x, 0, 0);
    drain(&mut rx);
    (world, rx, servitor)
}

#[test]
fn an_ordered_skill_says_why_it_was_refused() {
    const SKILL: i32 = 4710;
    let (mut world, mut rx, s) = servitor_with_skill((SKILL, 400, 100_000), 100);

    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));

    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));
    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NOT_ENOUGH_MP
    ));
    assert!(!world.objects.has_component::<Casting>(&s));
}

#[test]
fn an_ordered_skill_out_of_range_walks_the_summon_in() {
    const SKILL: i32 = 4711;
    let (mut world, mut rx, s) = servitor_with_skill((SKILL, 100, 0), 1_000);
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));

    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, true);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));
    assert!(!world.objects.has_component::<SummonCastOrder>(&s));

    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    assert!(
        world.objects.has_component::<SummonCastOrder>(&s),
        "the cast is pending"
    );
    assert!(
        world.objects.get_component::<Movement>(&s).is_some(),
        "and it is walking to its target"
    );
    assert!(!world.objects.has_component::<Casting>(&s));

    world.position_mut(s).x = 950;
    assert!(summon_cast_think(&mut world, s));
    assert!(!world.objects.has_component::<SummonCastOrder>(&s));
}

#[test]
fn summon_window_packets_reach_the_owner_and_the_party() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut mate = ingame_player(&mut world, CID + 1, BYSTANDER, 50, 0, 0);
    make_party(&mut world, &[OWNER, BYSTANDER], LootRule::FindersKeepers);
    drain(&mut rx);
    drain(&mut mate);

    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    let owner_pkts = drain(&mut rx);
    assert!(
        owner_pkts
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::PET_STATUS_UPDATE)),
        "PetStatusUpdate rides with PetSummonInfo"
    );
    assert!(
        owner_pkts.iter().any(
            |p| p.first() == Some(&server_packets::opcodes::RELATION_CHANGED)
                && p[2..6] == s.to_le_bytes()
        ),
        "RelationChanged for the summon"
    );
    assert!(
        drain(&mut mate)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PARTY_PET_WINDOW_ADD)),
        "the party sees it appear"
    );

    unsummon(&mut world, s);
    let delete = drain(&mut rx)
        .into_iter()
        .find(|p| p.first() == Some(&server_packets::opcodes::PET_DELETE))
        .expect("PetDelete");
    assert_eq!(delete[5..9], s.to_le_bytes(), "summon type, then its id");
    assert!(
        drain(&mut mate)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PARTY_PET_WINDOW_DELETE)),
        "and disappear"
    );
}

#[test]
fn a_new_servitor_takes_its_owners_buffs() {
    use data::model::components::skills::Buffs;
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());
    crate::game_loop::skills::effects::apply_continuous_effects(
        &mut world, OWNER, OWNER, &buff, None,
    );
    assert!(
        world
            .objects
            .get_component::<Buffs>(&OWNER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == buff.id)),
        "the owner carries it"
    );

    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert!(
        world
            .objects
            .get_component::<Buffs>(&s)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == buff.id)),
        "and so does its new servitor"
    );
}

fn stat_buff(stat: Stat, mode: model::stats::StatModifierType, amount: f64) -> Skill {
    Skill {
        id: 9_100,
        level: 1,
        abnormal_time: 1200,
        effects: vec![SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat,
                mode,
                amount,
                ..Default::default()
            },
        )],
        ..Default::default()
    }
}

fn share_pain(world: &mut World, percent: f64) {
    let buff = stat_buff(
        Stat::TransferDamageSummonPercent,
        model::stats::StatModifierType::Diff,
        percent,
    );
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(world, OWNER, OWNER, &buff, None);
}

/// The share is integer math, `(int) amount * (int) percent / 100`, capped at
/// the servitor's HP less one: a 10.7 hit at 33 % moves 3.
#[test]
fn transfer_pain_moves_an_integer_share_to_the_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    share_pain(&mut world, 33.0);
    let hp = |world: &World| world.vitals(servitor).cur_hp;
    let before = hp(&world);

    combat::player_receive_damage(&mut world, OWNER, FOE, 10.7);
    assert_eq!(before - hp(&world), 3.0, "(10 × 33) / 100 = 3");

    world.vitals_mut(servitor).cur_hp = 2.9;
    combat::player_receive_damage(&mut world, OWNER, FOE, 10.7);
    assert_eq!(hp(&world), 1.9, "(int) 2.9 − 1 = 1 moved");
}

/// A fall or drowning tick names the player as its own attacker, so Transfer
/// Pain moves nothing.
#[test]
fn transfer_pain_moves_nothing_of_a_fall() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    share_pain(&mut world, 50.0);
    let hp = |world: &World, oid: i32| world.vitals(oid).cur_hp;
    let (before, owner_before) = (hp(&world, servitor), hp(&world, OWNER));

    combat::player_receive_damage_ex(
        &mut world,
        OWNER,
        OWNER,
        20.0,
        combat::DamageHit {
            direct_to_hp: true,
            ..Default::default()
        },
    );
    assert_eq!(hp(&world, servitor), before, "the servitor took nothing");
    assert_eq!(
        owner_before - hp(&world, OWNER),
        20.0,
        "the owner took it all"
    );
}

#[test]
fn a_player_attacker_hears_the_servitors_share() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let rival = OWNER + 7;
    let mut rival_rx = ingame_caster(&mut world, CID + 7, rival, 60, 0);
    summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    share_pain(&mut world, 50.0);
    drain(&mut rival_rx);

    combat::player_receive_damage(&mut world, OWNER, rival, 20.0);
    let out = drain(&mut rival_rx);
    let pkt = find_sm(
        &out,
        server_packets::sm_ids::YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR,
    )
    .expect("the split is reported");
    // Opcode, id (i16), count (u8), then two (type u8, int) pairs: 10 to the
    // owner, 10 to the servitor.
    assert_eq!(i32::from_le_bytes(pkt[5..9].try_into().unwrap()), 10);
    assert_eq!(i32::from_le_bytes(pkt[10..14].try_into().unwrap()), 10);
}

#[test]
fn a_summons_blow_meets_cp_first() {
    let victim = OWNER + 7;
    let (mut world, servitor) = servitor_and_player(victim, 60);
    {
        let pv = world.comp_mut::<PlayerVitals>(victim);
        (pv.max_cp, pv.cur_cp) = (1000, 1000.0);
    }
    let hp = world.vitals(victim).cur_hp;

    combat::player_receive_damage(&mut world, victim, servitor, 100.0);
    assert_eq!(world.comp::<PlayerVitals>(victim).cur_cp, 900.0);
    assert_eq!(world.vitals(victim).cur_hp, hp);
}

#[test]
fn a_shielded_summon_sends_its_share_to_the_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let buff = stat_buff(
        Stat::TransferDamageToPlayer,
        model::stats::StatModifierType::Diff,
        50.0,
    );
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &buff, None);
    world.objects.add_components(
        &servitor,
        model::components::combat::TransferDamageTo(OWNER),
    );
    let hp = |world: &World, oid: i32| world.vitals(oid).cur_hp;
    let (summon_before, owner_before) = (hp(&world, servitor), hp(&world, OWNER));

    combat::npc_receive_damage(
        &mut world,
        servitor,
        FOE,
        20.0,
        combat::DamageHit::default(),
    );
    assert_eq!(
        owner_before - hp(&world, OWNER),
        10.0,
        "the owner took half"
    );
    assert_eq!(
        summon_before - hp(&world, servitor),
        10.0,
        "the summon the rest"
    );
}

#[test]
fn the_owner_hears_of_blows_on_the_pet_but_not_of_dot_ticks() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let pet = summoned_pet(&mut world);
    drain(&mut rx);

    combat::npc_receive_damage(
        &mut world,
        pet,
        FOE,
        1.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert!(!has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1
    ));
    combat::npc_receive_damage(&mut world, pet, FOE, 1.0, combat::DamageHit::default());
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1
    ));
}

#[test]
fn a_summons_attack_speed_multiplier_follows_its_buffs() {
    let (mut world, _db, _l) = servitor_world();
    let mut t = world.data.npc_data.get(PANTHER).unwrap().clone();
    t.base_p_atk_spd = 333.0;
    t.base_dex = 0; // `calcBonus` answers 1
    world.data.npc_data.insert_for_test(t.clone());
    let buff_of = |skill: &Skill| model::skill::active_buff::ActiveBuff {
        skill_id: skill.id,
        effects: skill.stat_modifier_effects(),
        ..test_buff()
    };
    let none = Buffs(vec![]);
    let mul = data::model::npc_stats::npc_atk_spd_multiplier(&world.data, &t, &none);
    assert!((mul - 1.0).abs() < 1e-9, "unbuffed at base 333: {mul}");

    let haste = buff_of(&stat_buff(
        Stat::PhysicalAttackSpeed,
        model::stats::StatModifierType::Per,
        20.0,
    ));
    let flat = buff_of(&stat_buff(
        Stat::PhysicalAttackSpeed,
        model::stats::StatModifierType::Diff,
        33.3,
    ));
    let mul =
        data::model::npc_stats::npc_atk_spd_multiplier(&world.data, &t, &Buffs(vec![haste, flat]));
    assert!((mul - 1.3).abs() < 1e-9, "1.2 × 1 + 33.3 / 333: {mul}");
}

fn servitor_100_from_its_owner() -> (World, i32) {
    let (mut world, _rx) = owner_world();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    // The spawn offset rolls +100, then 0.
    world.force_rolls([200, 100]);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    (world, servitor)
}

#[test]
fn a_passive_summon_sidesteps_a_strangers_blow() {
    let (mut world, servitor) = servitor_100_from_its_owner();

    combat::npc_receive_damage(
        &mut world,
        servitor,
        OWNER,
        1.0,
        combat::DamageHit::default(),
    );
    assert!(world.objects.get_component::<Movement>(&servitor).is_none());

    // Rolls: 99 is no real-target break, 90 is a 0° turn, so the point is 70
    // past the owner: (-70, 0). The step waits for the avoid task's next 100 ms
    // run.
    world.force_rolls([99, 90]);
    combat::npc_receive_damage(&mut world, servitor, FOE, 1.0, combat::DamageHit::default());
    assert!(world.objects.get_component::<Movement>(&servitor).is_none());
    world.tick += 1;
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    let m = world.comp::<Movement>(servitor);
    assert_eq!((m.0.dest_x, m.0.dest_y), (-70, 0));
}

#[test]
fn a_defending_or_distant_summon_does_not_sidestep() {
    let (mut world, servitor) = servitor_100_from_its_owner();
    world.position_mut(servitor).x = 141;
    let steps_aside = |world: &mut World| {
        // Rolls: no real-target break (99), then the step's turn (0°), had
        // there been one.
        world.force_rolls([99, 90]);
        combat::npc_receive_damage(world, servitor, FOE, 1.0, combat::DamageHit::default());
        world.clear_forced_rolls();
        world
            .objects
            .has_component::<data::model::components::summons::SummonAvoidPending>(&servitor)
    };
    assert!(
        !steps_aside(&mut world),
        "141 from its owner is outside 2 × 70"
    );
    world.tick += 1;
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    assert!(world.objects.get_component::<Movement>(&servitor).is_none());

    world.position_mut(servitor).x = 100;
    world.comp_mut::<ServitorOf>(servitor).defending = true;
    assert!(
        !steps_aside(&mut world),
        "a defending summon does not sidestep"
    );

    world.comp_mut::<ServitorOf>(servitor).defending = false;
    assert!(steps_aside(&mut world), "a passive one does");
}

#[test]
fn a_dead_summons_hate_passes_to_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    add_hate(&mut world, FOE, servitor, 50.0, 20.0);
    add_hate(&mut world, FOE, OWNER, 5.0, 1.0);

    crate::game_loop::npc::death::npc_do_die(&mut world, servitor, FOE);
    let info = world.comp::<AggroList>(FOE).0.get(&OWNER).copied().unwrap();
    assert_eq!((info.hate, info.damage), (55.0, 21.0));
}

#[test]
fn the_owners_relation_changed_lists_its_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let mut late = ingame_player(&mut world, CID + 1, BYSTANDER, 50, 0, 0);
    drain(&mut late);
    visibility::on_enter_world(&world, CID + 1, BYSTANDER);
    let rc = drain(&mut late)
        .into_iter()
        .find(|p| {
            p[0] == server_packets::opcodes::RELATION_CHANGED
                && p[1] == 0x04
                && p[4..8] == OWNER.to_le_bytes()
        })
        .expect("the owner's RelationChanged");
    assert_eq!(
        i16::from_le_bytes(rc[2..4].try_into().unwrap()),
        2,
        "owner + servitor"
    );
    assert_eq!(rc[18..22], s.to_le_bytes(), "the servitor's entry");
}

#[test]
fn a_defending_servitor_goes_for_whoever_strikes_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    combat::apply_attack_damage(&mut world, FOE, OWNER, 10.0, false, false, None, 0);
    assert_ne!(
        world.comp::<NpcAi>(oid).intention,
        NpcIntention::Attack,
        "a passive servitor leaves its owner's fight alone"
    );

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 2, false, false);
    combat::apply_attack_damage(&mut world, FOE, OWNER, 10.0, false, false, None, 0);
    assert!(hate_on(&world, oid, FOE) > 0.0, "it takes the attacker");
    assert_eq!(world.comp::<NpcAi>(oid).intention, NpcIntention::Attack);
}

#[test]
fn a_servitor_left_3000_behind_stops_and_holds() {
    let (mut world, _rx, oid) = owner_with_servitor();

    assert!(!follows_to(&mut world, oid, 5000), "no cross-map walk");
    assert!(
        !world.comp::<ServitorOf>(oid).following,
        "it stops following"
    );
    assert!(
        world.objects.has_component::<SummonHold>(&oid),
        "and holds its ground"
    );
}

#[test]
fn a_servitor_enters_and_leaves_combat_stance_with_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    drain(&mut rx);

    combat::refresh_attack_stance(&mut world, OWNER);
    let starts: Vec<i32> = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::AUTO_ATTACK_START)
        .map(|p| i32::from_le_bytes([p[1], p[2], p[3], p[4]]))
        .collect();
    assert!(starts.contains(&oid), "the servitor draws");
    assert!(starts.contains(&OWNER), "with its owner");

    world.tick += combat::COMBAT_STANCE_TICKS;
    combat::stance_tick(&mut world);
    let stops: Vec<i32> = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::AUTO_ATTACK_STOP)
        .map(|p| i32::from_le_bytes([p[1], p[2], p[3], p[4]]))
        .collect();
    assert!(stops.contains(&oid), "the servitor stands down");
    assert!(stops.contains(&OWNER), "with its owner");
}
