//! Q00210 — obtaining a wolf pet. Not a trial; it sits in this block only
//! because its quest number falls between them.

use super::super::*;

/// Q00210 Obtain a Wolf Pet: the four-NPC dialog chain (Lundy → Bella → Bynn
/// → Sydnia → Lundy) advances cond 1→4 and hands over the Wolf Collar (2375),
/// one-time.
#[test]
fn quest_q00210_wolf_pet_chain() {
    let [lundy, bella, bynn, sydnia] = npc_oids();
    let (mut world, _rx) = quest_world(
        15,
        &[
            (lundy, 30827),
            (bella, 30256),
            (bynn, 30335),
            (sydnia, 30321),
        ],
        &[(2375, "Wolf Collar", false)],
    );
    world.id_pool = 0x3000_0000..0x3000_0100; // the reward allocates the collar's oid

    let q = "Q00210_ObtainAWolfPet";
    accept_quest(&mut world, lundy, q, "30827-03.htm");

    // An out-of-order click is refused: Bynn (cond 2) while still at cond 1.
    event(&mut world, bynn, q, "30335-02.html");
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(1),
        "cond guard holds — no skipping ahead"
    );

    let steps = [
        (bella, "30256-03.html", 2),
        (bynn, "30335-02.html", 3),
        (sydnia, "30321-02.html", 4),
    ];
    walk_dialog(&mut world, q, &steps);

    assert_eq!(
        item_count(&world, 3001, 2375),
        0,
        "no collar until the payout"
    );
    event(&mut world, lundy, q, "30827-05.html");
    assert_eq!(item_count(&world, 3001, 2375), 1, "Wolf Collar rewarded");
    assert!(
        quest_completed(&world, 3001, q),
        "one-time quest stays COMPLETED"
    );
}

/// Q00210 refuses a starter below level 15 with `no_level.htm` and does not
/// start (Java `addCondMinLevel(15, "no_level.htm")`).
#[test]
fn quest_q00210_refused_below_level_15() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let lundy = NPC_OID;
    add_test_npc(&mut world, lundy, 30827, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    set_level(&mut world, 3001, 14);
    drain(&mut rx);

    let q = "Q00210_ObtainAWolfPet";
    talk(&mut world, lundy, q);
    // `no_level.htm` is a `.htm` file, so it ships as ExNpcQuestHtmlMessage
    // (the quest window), not a plain NpcHtmlMessage.
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_quest_html(p))
        .expect("quest html");
    assert!(
        html.contains("level requirements") || html.contains("level 15"),
        "the level gate, got: {html}"
    );
    // The talk creates a CREATED state (Java `getQuestState(player, true)`) but
    // the gate keeps it un-started (cond 0, never `startQuest`).
    assert!(!quest_started(&world, 3001, q), "the quest never started");
}
