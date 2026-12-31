use super::*;

fn alliance_page(name: &str) -> String {
    script_page("village_master/AllianceMaster", name, NPC_OID)
}

#[test]
fn alliance_master_gates_every_page_but_the_menu_on_having_a_clan() {
    // (clan id, requested page or a talk, expected page)
    let cases: [(i32, Option<&str>, &str); 7] = [
        (0, None, "9001-01.htm"),
        (0, Some("9001-02.htm"), "9001-04.htm"),
        (0, Some("9001-03.htm"), "9001-04.htm"),
        (0, Some("9001-01.htm"), "9001-01.htm"),
        (7, Some("9001-02.htm"), "9001-02.htm"),
        (7, Some("9001-03.htm"), "9001-03.htm"),
        (7, Some("9001-01.htm"), "9001-01.htm"),
    ];
    for (clan_id, requested, expected) in cases {
        let (mut world, _db_rx, _link_rx) = quest_test_world();
        add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 70, 100, 0, 0);
        let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        world.player_mut(3001).clan_id = clan_id;
        drain(&mut rx);
        match requested {
            Some(page) => event(&mut world, NPC_OID, "AllianceMaster", page),
            None => talk(&mut world, NPC_OID, "AllianceMaster"),
        }
        assert_eq!(
            any_html(&mut rx),
            alliance_page(expected),
            "clan {clan_id} asking for {requested:?} should get {expected}"
        );
    }
}
