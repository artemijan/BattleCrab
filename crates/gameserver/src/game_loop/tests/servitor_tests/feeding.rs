use super::*;
use commons::config::IniSection;

#[test]
fn the_feed_tick_burns_food_and_a_hungry_pet_eats() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_food(&mut world, 100);
    let pet_oid = plain_wolf(&mut world);
    let mut t = world.data.pet_data.get(WOLF_NPC).unwrap().clone();
    t.food = vec![9668, WOLF_FOOD];
    world.data.pet_data.insert_for_test(t);
    put_food_in_pet(&mut world, 2);
    assert_eq!(fed(&world, pet_oid), 248, "starts full");

    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);
    assert_eq!(fed(&world, pet_oid), 238, "one normal-rate helping burned");
    assert_eq!(
        pet_item_count(&world, WOLF_FOOD),
        2,
        "full pet leaves the stack alone"
    );

    world.comp_mut::<PetOf>(pet_oid).fed = 100;
    drain(&mut rx);
    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);
    assert_eq!(fed(&world, pet_oid), 190, "burned 10, then ate 100");
    assert_eq!(
        pet_item_count(&world, WOLF_FOOD),
        1,
        "exactly one helping consumed"
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOUR_PET_WAS_HUNGRY_SO_IT_ATE_S1
    ));
    assert!(
        has_opcode(&out, server_packets::opcodes::MAGIC_SKILL_USE),
        "PetFood.useFood shows the skill"
    );
}

#[test]
fn a_starving_pet_stays_unfed_or_leaves_on_a_roll_under_30() {
    use server_packets::sm_ids;
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = wolf_with_food(&mut world, 4);
    drain(&mut rx);

    world.force_roll(30);
    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);
    assert_eq!(pet_of(&world, OWNER), Some(pet_oid), "the pet stayed");
    assert_eq!(
        fed(&world, pet_oid),
        0,
        "floored, not negative, and it did not eat"
    );
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 2);
    assert!(
        crate::game_loop::servitor::is_uncontrollable(&world, pet_oid),
        "an empty bar means starving"
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS
    ));
    assert!(
        out.iter().any(|p| is_ex(p, 0xBF)
            && p[3..7] == pet_oid.to_le_bytes()
            && p[7..11] == 0x64i32.to_le_bytes()),
        "ExChangeNpcState(pet, 0x64)"
    );

    world.comp_mut::<PetOf>(pet_oid).fed = 4;
    world.force_roll(29);
    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);
    assert!(pet_of(&world, OWNER).is_none(), "the pet left");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_PET_IS_TIRED_OF_STARVING_AND_HAS_LEFT_YOU
    ));
}

#[test]
fn feeding_is_capped_at_max_meal() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_food(&mut world, 100);
    let pet_oid = plain_wolf(&mut world);
    world.comp_mut::<PetOf>(pet_oid).fed = 200;

    crate::game_loop::servitor::apply_feed(&mut world, pet_oid, 100);
    assert_eq!(
        fed(&world, pet_oid),
        248,
        "200 + 100 clamped to max_meal, not banked"
    );
}

#[test]
fn items_travel_to_the_pet_and_back() {
    use crate::game_loop::servitor::{handle_get_item_from_pet, handle_give_item_to_pet};
    let (mut world, _db, _l) = servitor_world();
    let (_pet_oid, food_oid, _rx) = pet_with_food(&mut world);
    let in_pet = |world: &World| world.comp::<PetInventory>(OWNER).0.items()[0];

    world.tick += 20;
    handle_give_item_to_pet(&mut world, CID, &item_count_body(food_oid, 3));
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 3);
    assert_eq!(
        item_count(&world, OWNER, WOLF_FOOD),
        2,
        "the owner keeps the remainder"
    );
    let taken = in_pet(&world).object_id;
    world.tick += 20;
    handle_get_item_from_pet(&mut world, CID, &item_count_body(taken, 3));
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 0);
    assert_eq!(
        item_count(&world, OWNER, WOLF_FOOD),
        5,
        "all five back with the owner"
    );

    world.bag_mut(OWNER).set_item_enchant(food_oid, 3);
    world.tick += 20;
    handle_give_item_to_pet(&mut world, CID, &item_count_body(food_oid, 5));
    let whole = in_pet(&world);
    assert_eq!(whole.enchant_level, 3);
    world.tick += 20;
    handle_get_item_from_pet(&mut world, CID, &item_count_body(whole.object_id, 5));
    let back = *world.bag(OWNER).first_of_item(WOLF_FOOD).unwrap();
    assert_eq!((back.count, back.enchant_level), (5, 3));
}

#[test]
fn fullfood_fills_a_pet_and_refuses_a_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);

    {
        let p = world.comp_mut::<PetOf>(pet);
        p.fed = 1;
    }
    // `is_gm` resolves the level through `AdminData`, which the test world
    // loads empty, and `use_admin_command` is silent for a non-GM, so load the
    // real table.
    world.data.admin = data::AdminData::load_from(DIST).into();
    world
        .player_mut(OWNER)
        // `admin_fullfood` needs access level 100 (Master); a level 70 GM is
        // refused.
        .access_level = 100;
    world.objects.add_components(&OWNER, TargetRef(Some(pet)));
    drain(&mut rx);
    crate::game_loop::admin::use_admin_command(&mut world, CID, "admin_fullfood", false);

    let p = world.comp::<PetOf>(pet);
    assert_eq!(p.fed, p.max_fed, "the bar is filled to max");
    let refused = server_packets::sm_ids::INVALID_TARGET;
    assert!(!has_system_message(&drain(&mut rx), refused));

    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    world
        .objects
        .add_components(&OWNER, TargetRef(Some(servitor)));
    drain(&mut rx);
    crate::game_loop::admin::use_admin_command(&mut world, CID, "admin_fullfood", false);
    assert!(
        has_system_message(&drain(&mut rx), refused),
        "a servitor is refused"
    );
    assert!(
        !world.objects.has_component::<PetOf>(&servitor),
        "a servitor never grows a food bar from //fullfood"
    );
}

#[test]
fn dismount_stores_the_drained_feed_on_the_collar_row() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    world
        .data
        .categories
        .insert_for_test("WOLF_GROUP", &[WOLF_NPC]);
    let pet = summon_pet(&mut world, OWNER).expect("summoned");
    // A full gauge: a hungry pet cannot be mounted.
    let full = {
        let p = world.comp_mut::<PetOf>(pet);
        p.fed = p.max_fed;
        p.fed
    };

    crate::game_loop::client::user_commands::mount(&mut world, CID, OWNER);
    {
        let p = world.player(OWNER);
        assert!(p.is_mounted(), "the wolf was ridden");
        assert_eq!(
            p.mount_collar_object_id, collar,
            "the collar link rides along"
        );
        assert_eq!(p.mount_feed, full, "the pet's food carried onto the gauge");
    }

    world.player_mut(OWNER).mount_feed = 37;
    crate::game_loop::admin::mounts::dismount(&mut world, OWNER);

    let p = world.player(OWNER);
    assert!(!p.is_mounted());
    assert_eq!(p.mount_collar_object_id, 0, "the link cleared");
    assert_eq!(
        world.comp::<PlayerPets>(OWNER).0[&collar].fed,
        37,
        "the drained gauge went back onto the pets row"
    );
}

#[test]
fn a_starving_pet_ignores_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));
    world.comp_mut::<PetOf>(pet).fed = 0;
    drain(&mut rx);

    handle_pet_action(&mut world, CID, OWNER, "PetAttack", 0, false, false);

    assert_eq!(hate_on(&world, pet, FOE), 0.0, "the order is refused");
    assert!(
        has_system_message(
            &drain(&mut rx),
            server_packets::sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET
        ),
        "and the owner is told why"
    );
}

fn pet_with_food(world: &mut World) -> (i32, i32, UnboundedReceiver<bytes::Bytes>) {
    let rx = ingame_caster(world, CID, OWNER, 0, 0);
    register_food(world, 100);
    let pet_oid = plain_wolf(world);
    let food_oid = 7_300_001;
    give_item(world, OWNER, food_oid, WOLF_FOOD, 5);
    (pet_oid, food_oid, rx)
}

#[test]
fn a_dead_pet_takes_nothing() {
    let (mut world, _db, _l) = servitor_world();
    let (pet_oid, food_oid, mut rx) = pet_with_food(&mut world);
    world.vitals_mut(pet_oid).dead = true;
    drain(&mut rx);
    world.tick += 20;
    crate::game_loop::servitor::handle_give_item_to_pet(
        &mut world,
        CID,
        &item_count_body(food_oid, 1),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_IS_DEAD_AND_ANY_ATTEMPT_YOU_MAKE_TO_GIVE_IT_SOMETHING_GOES_UNRECOGNIZED
    ));
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 0);
}

#[test]
fn a_pet_refuses_a_load_past_the_number_limit() {
    const HEAVY: i32 = 9669;
    let (mut world, _db, _l) = servitor_world();
    let (_pet_oid, _food_oid, mut rx) = pet_with_food(&mut world);
    let mut heavy = world.data.item_data.get(WOLF_FOOD).unwrap().clone();
    heavy.item_id = HEAVY;
    heavy.weight = 2;
    world.data.item_data.insert_for_test(heavy);
    give_pet_item(&mut world, 7_200_002, HEAVY, 1);
    give_item(&mut world, OWNER, 7_300_002, HEAVY, i64::MAX);
    drain(&mut rx);
    world.tick += 20;
    crate::game_loop::servitor::handle_give_item_to_pet(
        &mut world,
        CID,
        &item_count_body(7_300_002, i64::MAX),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS_2
    ));
    assert_eq!(pet_item_count(&world, HEAVY), 1);
}

#[test]
fn giving_to_the_pet_too_fast_says_so() {
    let (mut world, _db, _l) = servitor_world();
    world.cfg.flood_protector = data::config::flood_protector::FloodProtectorsConfig::from_parser(
        &commons::config::PropertiesParser::from_content(
            "FloodProtector.ini",
            "FloodProtectorTransactionInterval = 100\n",
        ),
    );
    let (_pet_oid, food_oid, mut rx) = pet_with_food(&mut world);
    crate::game_loop::servitor::handle_give_item_to_pet(
        &mut world,
        CID,
        &item_count_body(food_oid, 1),
    );
    drain(&mut rx);
    crate::game_loop::servitor::handle_give_item_to_pet(
        &mut world,
        CID,
        &item_count_body(food_oid, 1),
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "You are giving items to pet too fast."))
    );
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 1);
}

#[test]
fn a_full_pet_bag_refuses_a_new_item() {
    let (mut world, _db, _l) = servitor_world();
    let (_pet_oid, food_oid, mut rx) = pet_with_food(&mut world);
    world.cfg.npc.inventory_maximum_pet = 0;
    drain(&mut rx);
    world.tick += 20;
    crate::game_loop::servitor::handle_give_item_to_pet(
        &mut world,
        CID,
        &item_count_body(food_oid, 1),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS
    ));
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 0);
}

#[test]
fn a_pet_item_reuse_is_stamped_on_the_pet() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_food(&mut world, 100);
    {
        let mut t = world.data.item_data.get(WOLF_FOOD).unwrap().clone();
        t.reuse_delay = 10_000;
        world.data.item_data.insert_for_test(t);
    }
    let pet_oid = plain_wolf(&mut world);
    put_food_in_pet(&mut world, 2);
    world.comp_mut::<PetOf>(pet_oid).fed = 50;
    let food_oid = world.comp::<PetInventory>(OWNER).0.items()[0].object_id;
    let body = food_oid.to_le_bytes().to_vec();

    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &body);
    assert_eq!(fed(&world, pet_oid), 150);
    assert!(crate::game_loop::items::item_reuse::remaining_ms(&world, pet_oid, food_oid) > 0);
    assert_eq!(
        crate::game_loop::items::item_reuse::remaining_ms(&world, OWNER, food_oid),
        0
    );

    world.tick += 20;
    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &body);
    assert_eq!(fed(&world, pet_oid), 150, "still cooling down");
}

#[test]
fn a_hungry_pet_with_no_food_list_is_only_warned_about() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    let mut t = world.data.pet_data.get(WOLF_NPC).unwrap().clone();
    t.food.clear();
    world.data.pet_data.insert_for_test(t);
    park_collar(&mut world, collar);
    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    world.comp_mut::<PetOf>(pet_oid).fed = 100;
    drain(&mut rx);

    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);

    assert_eq!(pet_of(&world, OWNER), Some(pet_oid));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_IS_VERY_HUNGRY_PLEASE_BE_CAREFUL
    ));
}

#[test]
fn hunger_halves_attack_speed_and_starving_halves_speed() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = plain_wolf(&mut world);
    let full = *world.comp::<CombatStats>(pet_oid);
    let full_run = world.comp::<Speeds>(pet_oid).run_spd;

    world.comp_mut::<PetOf>(pet_oid).fed = 140;
    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);
    assert_eq!(fed(&world, pet_oid), 130);
    let hungry = *world.comp::<CombatStats>(pet_oid);
    assert_eq!(hungry.p_atk_spd, full.p_atk_spd / 2);
    assert_eq!(hungry.m_atk_spd, full.m_atk_spd / 2);
    assert_eq!(
        world.comp::<Speeds>(pet_oid).run_spd,
        full_run,
        "a hungry pet still runs at full speed"
    );

    world.comp_mut::<PetOf>(pet_oid).fed = 5;
    world.force_roll(99);
    crate::game_loop::servitor::handle_feed_tick(&mut world, pet_oid);
    assert_eq!(world.comp::<Speeds>(pet_oid).run_spd, full_run * 0.5);
    drain(&mut rx);

    crate::game_loop::servitor::apply_feed(&mut world, pet_oid, 248);
    let fed_again = *world.comp::<CombatStats>(pet_oid);
    assert_eq!(fed_again.p_atk_spd, full.p_atk_spd);
    assert_eq!(world.comp::<Speeds>(pet_oid).run_spd, full_run);
    assert!(
        drain(&mut rx).iter().any(|p| is_ex(p, 0xBF)
            && p[3..7] == pet_oid.to_le_bytes()
            && p[7..11] == 0x65i32.to_le_bytes()),
        "ExChangeNpcState(pet, 0x65)"
    );
}
