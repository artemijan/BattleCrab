use super::*;

fn chest_opener(skill_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cc2_world();
    let open_chest = cc_skill(skill_id, SkillEffect::OpenChest, "NONE");
    world.data.skill_data.insert_for_test(open_chest);
    with_caster(world, CASTER)
}

#[test]
fn unlock_picks_a_by_skill_door_and_refuses_the_rest() {
    use data::door_data::DoorOpenMethod;

    let (mut world, _db, _l) = cc2_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.data.skill_data.insert_for_test(cc_skill(
        9403,
        SkillEffect::OpenDoor {
            chance: 50,
            is_item: false,
        },
        "NONE",
    ));
    let pickable = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9901, DoorOpenMethod::BySkill),
    );
    let mut plain = test_door(9902, DoorOpenMethod::ByClick);
    plain.x = 400;
    let plain_oid = crate::game_loop::npc::doors::spawn_door_for_test(&mut world, plain);

    let pick = |world: &mut World, door: i32, roll: i32| {
        world.clear_forced_rolls();
        world.force_rolls([roll; 4]);
        land(world, CASTER, door, 9403);
    };

    drain(&mut out);
    pick(&mut world, plain_oid, 0);
    let pkts = drain(&mut out);
    assert!(
        has_system_message(&pkts, server_packets::sm_ids::THIS_DOOR_CANNOT_BE_UNLOCKED),
        "a door that is not BY_SKILL cannot be picked at all"
    );
    assert!(!world.geo.doors.is_open(9902), "and it stays shut");

    pick(&mut world, pickable, 50);
    let pkts = drain(&mut out);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::YOU_HAVE_FAILED_TO_UNLOCK_THE_DOOR
        ),
        "a missed roll says so"
    );
    assert!(!world.geo.doors.is_open(9901), "and the door is still shut");

    pick(&mut world, pickable, 10);
    assert!(world.geo.doors.is_open(9901), "a passing roll opens it");
}

#[test]
fn unlocking_a_chest_depends_on_the_level_band() {
    let (mut world, _out) = chest_opener(9404);

    let in_band = NPC_OID;
    let out_of_band = NPC_OID + 1;
    // 18265 takes its level from the datapack, not from `add_test_npc`, so the
    // caster's level is the variable.
    add_test_npc(&mut world, in_band, 18265, "Chest", 25, 100, 0, 0);
    add_test_npc(&mut world, out_of_band, 18265, "Chest", 25, 150, 0, 0);
    let chest_level = effects::creature_level_for_test(&world, in_band);
    set_level(&mut world, CASTER, chest_level - 5);
    land(&mut world, CASTER, in_band, 9404);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&in_band)
            .is_some_and(|v| v.dead),
        "a box within the band is opened — which kills it"
    );
    let npc = world.comp::<model::npc::Npc>(in_band);
    assert!(npc.special_drop, "and it rolls its own drop list");
    assert!(!npc.must_reward_exp_sp, "but pays no exp/sp");

    set_level(&mut world, CASTER, chest_level - 20);
    land(&mut world, CASTER, out_of_band, 9404);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&out_of_band)
            .is_some_and(|v| !v.dead),
        "a box outside the band is not opened"
    );
    assert!(
        world
            .objects
            .get_component::<AggroList>(&out_of_band)
            .and_then(|a| a.0.get(&CASTER).map(|i| i.hate))
            .unwrap_or(0.0)
            > 0.0,
        "it turns on the caster instead"
    );
}

#[test]
fn a_smashed_chest_and_an_unlocked_one_do_not_share_a_drop_table() {
    let (mut world, _out) = chest_opener(9405);
    world.data.experience =
        data::ExperienceData::from_table(vec![0, 0, 1000, 2000, 3000, 4000, 5000], 6).into();
    let chest = NPC_OID;
    add_test_npc(&mut world, chest, 18265, "Chest", 25, 100, 0, 0);
    {
        let mut t = world.data.npc_data.get(18265).cloned().expect("Chest");
        t.exp = 500.0;
        t.sp = 50.0;
        world.data.npc_data.insert_for_test(t);
    }
    let template = world
        .data
        .npc_data
        .get(18265)
        .cloned()
        .expect("18265 is a Chest on this dist");

    assert!(
        world.data.npc_data.get(21801).is_none(),
        "the remap target does not exist on this dist — recorded, not assumed"
    );
    assert!(
        crate::game_loop::death::chest_drop_template(&world, chest, &template).is_none(),
        "so a smashed chest falls back to its own list"
    );

    register_npc_kind(&mut world, 21801, "Monster");
    assert_eq!(
        crate::game_loop::death::chest_drop_template(&world, chest, &template).map(|t| t.id),
        Some(21801),
        "a chest that was not unlocked rolls 21801's drop list, not its own"
    );

    let exp_before = world
        .objects
        .get_component::<Player>(&CASTER)
        .map_or(0, |p| p.exp);
    let chest_level = effects::creature_level_for_test(&world, chest);
    set_level(&mut world, CASTER, chest_level);
    land(&mut world, CASTER, chest, 9405);
    assert!(
        crate::game_loop::death::chest_drop_template(&world, chest, &template).is_none(),
        "an unlocked chest always rolls its own list"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&CASTER)
            .map_or(0, |p| p.exp),
        exp_before,
        "and pays no exp — `setMustRewardExpSp(false)`"
    );
}
