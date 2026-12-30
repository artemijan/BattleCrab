//! The alliance master menu every village master carries
//! (`village_master/AllianceMaster`).

use super::*;

/// AllianceMaster's dist page, run through the same strip the cache applies.
fn alliance_page(name: &str) -> String {
    dist_page(
        &format!("data/scripts/village_master/AllianceMaster/{name}"),
        NPC_OID,
    )
}

/// Talking to any village master opens the alliance menu, with no clan check,
/// so a clanless player does see the two buttons; every page *except* the menu
/// needs a clan. The asymmetry is the whole script: the clanless player is
/// refused on click, not on open.
#[test]
fn alliance_master_gates_every_page_but_the_menu_on_having_a_clan() {
    // (clan id, requested page or a talk, expected page)
    let cases: [(i32, Option<&str>, &str); 7] = [
        (0, None, "9001-01.htm"),                // the menu, not the clan refusal
        (0, Some("9001-02.htm"), "9001-04.htm"), // create, clanless → refused
        (0, Some("9001-03.htm"), "9001-04.htm"), // dissolve, clanless → refused
        (0, Some("9001-01.htm"), "9001-01.htm"), // the menu is NOT gated
        (7, Some("9001-02.htm"), "9001-02.htm"), // in a clan → the real page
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
