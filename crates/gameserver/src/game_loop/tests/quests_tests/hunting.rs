use super::*;

#[test]
fn quest_q00344_1000_years_the_end_of_lamentation() {
    let [gilmore, kaien] = npc_oids();
    let (mut world, _rx) = quest_world(
        50,
        &[(gilmore, 30754), (kaien, 30623)],
        &[
            (4269, "Articles of Sacrifice", true),
            (4271, "Old Hilt", true),
            (1874, "Oriharukon Ore", false),
        ],
    );
    register_npc(&mut world, 20236, "Monster", 50);
    let q = "Q00344_1000YearsTheEndOfLamentation";
    accept_quest(&mut world, gilmore, q, "30754-04.htm");
    kill_mob(&mut world, NPC_OID + 10, 20236, 50, 0);
    assert_eq!(
        item_count(&world, 3001, 4269),
        1,
        "Cave Servant drops an Article"
    );
    give_item(&mut world, 3001, 0x0344_0000, 4269, 4);
    world.force_roll(0);
    world.force_roll(0);
    event(&mut world, gilmore, q, "30754-08.html");
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(2),
        "relic jackpot → cond 2"
    );
    assert_eq!(
        item_count(&world, 3001, 4271),
        1,
        "received the Old Hilt relic"
    );
    assert_eq!(
        item_count(&world, 3001, 4269),
        0,
        "articles consumed by the turn-in"
    );
    world.force_roll(0);
    talk(&mut world, kaien, q);
    assert_eq!(
        item_count(&world, 3001, 1874),
        25,
        "Kaien pays 25 Oriharukon Ore for the hilt"
    );
    assert_eq!(item_count(&world, 3001, 4271), 0, "hilt consumed");
    assert_eq!(quest_cond(&world, 3001, q), Some(1), "back to collecting");
    give_item(&mut world, 3001, 0x0344_0001, 4269, 3);
    let a = item_count(&world, 3001, 57);
    world.force_roll(500);
    event(&mut world, gilmore, q, "30754-08.html");
    assert_eq!(
        item_count(&world, 3001, 57),
        a + 180,
        "3 articles → 180 adena"
    );
    assert_eq!(item_count(&world, 3001, 4269), 0, "articles consumed");
}

#[test]
fn q00344_level_window_is_48_to_55() {
    let (mut world, _db, _l) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30754, "Folk", 50, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let q = "Q00344_1000YearsTheEndOfLamentation";
    for (level, expect) in [
        (55, "so they can rest in peace"),
        (56, "max Lv.55"),
        (47, "max Lv.55"),
    ] {
        set_level(&mut world, 3001, level);
        drain(&mut rx);
        talk(&mut world, NPC_OID, q);
        let html = any_html(&mut rx);
        assert!(html.contains(expect), "level {level}: {html}");
    }
}
