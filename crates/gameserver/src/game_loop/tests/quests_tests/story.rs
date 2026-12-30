//! Q00001-Q00199 — the newbie village and main story quests.

use super::*;

/// Q00109 In Search of the Nest: the three-NPC cond 1→2→3 chain ends in a
/// one-time completion. Each step shows its page (F61: Java shows none).
#[test]
fn quest_q00109_multi_cond_one_time() {
    let (pierce, corpse, kahman) = (NPC_OID, NPC_OID + 1, NPC_OID + 2);
    let (mut world, mut rx) = quest_world(
        85,
        &[(pierce, 31553), (corpse, 32015), (kahman, 31554)],
        &[(14858, "Scout's Note", true)],
    );
    let q = "Q00109_InSearchOfTheNest";

    // Below 81 Pierce turns the player away.
    set_level(&mut world, 3001, 80);
    drain(&mut rx);
    talk(&mut world, pierce, q);
    assert!(any_html(&mut rx).contains("level 81 or above"));
    set_level(&mut world, 3001, 81);

    talk(&mut world, pierce, q);
    drain(&mut rx);
    event(&mut world, pierce, q, "31553-02.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));
    assert!(
        any_html(&mut rx).contains("Swamp of Screams"),
        "accept page"
    );

    // Out of order, Kahman's payout does nothing.
    event(&mut world, kahman, q, "31554-02.html");
    assert!(any_html(&mut rx).is_empty());
    assert_eq!(quest_cond(&world, 3001, q), Some(1));

    // The corpse: cond 2 + the note.
    event(&mut world, corpse, q, "32015-02.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(2));
    assert_eq!(item_count(&world, 3001, 14858), 1);
    assert!(any_html(&mut rx).contains("you find a memo"));

    // Back to Pierce: cond 3, note taken.
    event(&mut world, pierce, q, "31553-06.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(3));
    assert_eq!(item_count(&world, 3001, 14858), 0);
    assert!(any_html(&mut rx).contains("Kahman"));

    // Kahman pays out; one-time exit keeps the COMPLETED state.
    let (adena, exp) = (item_count(&world, 3001, 57), world.player(3001).exp);
    event(&mut world, kahman, q, "31554-02.html");
    assert_eq!(item_count(&world, 3001, 57), adena + 900990);
    assert!(world.player(3001).exp > exp);
    assert!(
        quest_completed(&world, 3001, q),
        "one-time quest stays COMPLETED"
    );

    // Talking to Pierce again answers the already-completed page.
    drain(&mut rx);
    talk(&mut world, pierce, q);
    let html = any_html(&mut rx);
    assert!(
        html.contains("already completed") || html.contains("already been completed"),
        "already-completed message, got: {html}"
    );
}

#[test]
fn quest_q00110_to_the_primeval_isle() {
    let (mut world, mut rx) = quest_world(
        75,
        &[
            (NPC_OID, 31338),     // Anton
            (NPC_OID + 1, 32113), // Marquez
        ],
        &[(8777, "Ancient Book", true)],
    );
    let q = "Q00110_ToThePrimevalIsle";
    // Below the min level the empty-html gate blocks state creation.
    let _rx2 = ingame_player(&mut world, 2, 3002, 100, 200, 0);
    set_level(&mut world, 3002, 70);
    bypass(&mut world, 2, &format!("npc_{NPC_OID}_Script {q}"));
    assert_eq!(
        quest_cond(&world, 3002, q),
        None,
        "level-70 player can't start (empty-html gate)"
    );
    // Level-75 player: accept from Anton, deliver to Marquez.
    talk(&mut world, NPC_OID, q);
    drain(&mut rx);
    event(&mut world, NPC_OID, q, "31338-05.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));
    // F62: the accept page shows, and Anton's reminder is his own page.
    assert!(any_html(&mut rx).contains("Let me fetch the book"));
    talk(&mut world, NPC_OID, q);
    assert!(any_html(&mut rx).contains("Please take that book"));
    assert_eq!(
        item_count(&world, 3001, 8777),
        1,
        "Anton hands over the Ancient Book"
    );
    let a = item_count(&world, 3001, 57);
    event(&mut world, NPC_OID + 1, q, "32113-04.html");
    assert_eq!(
        item_count(&world, 3001, 57),
        a + 189208,
        "Marquez pays 189208 adena"
    );
    assert!(
        any_html(&mut rx).contains("In the days of old"),
        "reward page"
    );
    assert_eq!(
        item_count(&world, 3001, 8777),
        0,
        "book consumed on the one-time exit"
    );
    // One-time exit → COMPLETED, so a fresh talk is refused (not restarted).
    talk(&mut world, NPC_OID, q);
    assert_ne!(
        quest_cond(&world, 3001, q),
        Some(1),
        "quest does not restart"
    );
}

#[test]
fn quest_q00124_meeting_the_elroki() {
    let (marquez, asamah) = (NPC_OID, NPC_OID + 1);
    let (mut world, _rx) = quest_world(
        75,
        &[(marquez, 32113), (asamah, 32115)],
        &[(8778, "Mantarasa Egg", true)],
    );
    let q = "Q00124_MeetingTheElroki";
    talk(&mut world, NPC_OID, q);
    // Walk the cond chain 1 → 6 (on_event ignores which NPC fires the event).
    for (ev, expect) in [
        ("32113-03.html", 1),
        ("32113-04.html", 2),
        ("32114-04.html", 3),
        ("32115-06.html", 4),
        ("32117-05.html", 5),
        ("32118-04.html", 6),
    ] {
        event(&mut world, NPC_OID, q, ev);
        assert_eq!(
            quest_cond(&world, 3001, q),
            Some(expect),
            "after event {ev}"
        );
    }
    assert_eq!(
        item_count(&world, 3001, 8778),
        1,
        "Mantarasa Egg received at cond 6"
    );
    // Asamah pays out and finishes the quest.
    let a = item_count(&world, 3001, 57);
    talk(&mut world, NPC_OID + 1, q);
    assert_eq!(
        item_count(&world, 3001, 57),
        a + 100013,
        "Asamah pays 100013 adena"
    );
    assert_ne!(
        quest_cond(&world, 3001, q),
        Some(6),
        "one-time quest is finished"
    );
}

#[test]
fn quest_q00111_elrokian_hunters_proof() {
    let marquez = NPC_OID;
    let mushika = NPC_OID + 1;
    let asamah = NPC_OID + 2;
    let kirikachin = NPC_OID + 3;
    let (mut world, _rx) = quest_world(
        75,
        &[
            (marquez, 32113),
            (mushika, 32114),
            (asamah, 32115),
            (kirikachin, 32116),
        ],
        &[
            (8768, "Diary Fragment", true),
            (8769, "Expedition Member's Letter", true),
            (8770, "Ornithomimus Claw", true),
            (8771, "Deinonychus Bone", true),
            (8772, "Pachycephalosaurus Skin", true),
            (8773, "Practice Elrokian Trap", true),
            (8763, "Elrokian Trap", false),
            (8764, "Trap Stone", false),
        ],
    );
    for id in [22196, 22200] {
        register_npc(&mut world, id, "Monster", 75);
    }
    let q = "Q00111_ElrokianHuntersProof";
    // Start (memo 1 / cond 1) and walk the intro dialog steps.
    talk(&mut world, marquez, q);
    event(&mut world, marquez, q, "32113-03.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));
    talk(&mut world, mushika, q); // memo 1 → 2, cond 2
    assert_eq!(quest_cond(&world, 3001, q), Some(2));
    event(&mut world, asamah, q, "32115-03.html"); // memo 2 → 3, cond 3
    assert_eq!(quest_cond(&world, 3001, q), Some(3));
    event(&mut world, marquez, q, "32113-15.html"); // memo 3 → 4, cond 4
    assert_eq!(quest_cond(&world, 3001, q), Some(4));
    // Diary stage: 49 + one kill topping to 50 → cond 5.
    give_item(&mut world, 3001, 0x0111_0000, 8768, 49);
    kill_mob(&mut world, NPC_OID + 10, 22196, 75, 0); // give_item_randomly roll_f64 (0.0 < 0.51)
    assert_eq!(item_count(&world, 3001, 8768), 50, "diary tops to 50");
    assert_eq!(quest_cond(&world, 3001, q), Some(5));
    // Marquez takes the diary (memo 4 → 5); then hands out the Expedition Letter.
    talk(&mut world, marquez, q);
    assert_eq!(item_count(&world, 3001, 8768), 0, "diary consumed");
    event(&mut world, marquez, q, "32113-25.html"); // memo 5 → 6, cond 6, letter
    assert_eq!(quest_cond(&world, 3001, q), Some(6));
    assert_eq!(
        item_count(&world, 3001, 8769),
        1,
        "expedition letter received"
    );
    // Kirikachin (memo 6 → 7, takes letter, cond 7) then the flute steps.
    talk(&mut world, kirikachin, q);
    assert_eq!(quest_cond(&world, 3001, q), Some(7));
    assert_eq!(item_count(&world, 3001, 8769), 0, "letter consumed");
    event(&mut world, kirikachin, q, "32116-04.html"); // memo 7 → 8 (cond stays 7)
    event(&mut world, kirikachin, q, "32116-07.html"); // memo 8 → 9, cond 8
    assert_eq!(quest_cond(&world, 3001, q), Some(8));
    event(&mut world, asamah, q, "32115-06.html"); // memo 9 → 10, cond 9
    assert_eq!(quest_cond(&world, 3001, q), Some(9));
    event(&mut world, asamah, q, "32115-09.html"); // memo 10 → 11, cond 10
    assert_eq!(quest_cond(&world, 3001, q), Some(10));
    // Trophy stage: 9 claws + one kill to 10, with bone/skin already full → cond 11.
    give_item(&mut world, 3001, 0x0111_1000, 8770, 9);
    give_item(&mut world, 3001, 0x0111_2000, 8771, 10);
    give_item(&mut world, 3001, 0x0111_3000, 8772, 10);
    kill_mob(&mut world, NPC_OID + 11, 22200, 75, 0); // give_item_randomly roll_f64 (0.0 < 0.66)
    assert_eq!(item_count(&world, 3001, 8770), 10, "claws top to 10");
    assert_eq!(quest_cond(&world, 3001, q), Some(11));
    // Asamah forges the Practice Elrokian Trap (memo 11 → 12, cond 12, takes trophies).
    talk(&mut world, asamah, q);
    assert_eq!(quest_cond(&world, 3001, q), Some(12));
    assert_eq!(item_count(&world, 3001, 8773), 1, "practice trap forged");
    assert_eq!(
        item_count(&world, 3001, 8770)
            + item_count(&world, 3001, 8771)
            + item_count(&world, 3001, 8772),
        0,
        "trophies consumed"
    );
    // Kirikachin redeems it for the real trap + stones + reward, then exits.
    let a = item_count(&world, 3001, 57);
    event(&mut world, kirikachin, q, "32116-10.html");
    assert_eq!(
        item_count(&world, 3001, 8763),
        1,
        "real Elrokian Trap awarded"
    );
    assert_eq!(
        item_count(&world, 3001, 8764),
        100,
        "100 Trap Stones awarded"
    );
    assert_eq!(
        item_count(&world, 3001, 57),
        a + 1702800,
        "final adena reward"
    );
    assert_eq!(item_count(&world, 3001, 8773), 0, "practice trap consumed");
    assert_ne!(
        quest_cond(&world, 3001, q),
        Some(12),
        "one-time quest finished"
    );
}

/// Parameters for one "Help the …" pet-ticket quest (42/43/44) — they share a
/// single flow, differing only in NPCs, mobs, items and the level gate.
struct HelpQuest {
    q: &'static str,
    start_npc: i32,
    second_npc: i32,
    mob: i32,
    weapon: i32,
    piece: i32,
    artifact: i32, // the assembled Map / Gemstone
    ticket: i32,
    min_level: i32,
    accept: &'static str,
    weapon_ev: &'static str,
    assemble_ev: &'static str,
    second_ev: &'static str,
    final_ev: &'static str,
}

const HELP_QUESTS: [HelpQuest; 3] = [
    HelpQuest {
        q: "Q00042_HelpTheUncle",
        start_npc: 30828,  // Waters
        second_npc: 30735, // Sophya
        mob: 20068,        // Monster Eye Destroyer
        weapon: 291,       // Trident
        piece: 7548,
        artifact: 7549, // Map
        ticket: 7583,
        min_level: 25,
        accept: "30828-01.htm",
        weapon_ev: "30828-03.html",
        assemble_ev: "30828-06.html",
        second_ev: "30735-02.html",
        final_ev: "30828-09.html",
    },
    HelpQuest {
        q: "Q00043_HelpTheSister",
        start_npc: 30829,  // Cooper
        second_npc: 30097, // Galladucci
        mob: 20203,        // Dion Grizzly
        weapon: 220,       // Crafted Dagger
        piece: 7550,
        artifact: 7551, // Map
        ticket: 7584,
        min_level: 26,
        accept: "30829-01.htm",
        weapon_ev: "30829-03.html",
        assemble_ev: "30829-06.html",
        second_ev: "30097-02.html",
        final_ev: "30829-09.html",
    },
    HelpQuest {
        q: "Q00044_HelpTheSon",
        start_npc: 30827,  // Lundy
        second_npc: 30505, // Drikus
        mob: 20919,        // Maille Lizardman
        weapon: 168,       // Work Hammer
        piece: 7552,
        artifact: 7553, // Gemstone
        ticket: 7585,
        min_level: 24,
        accept: "30827-01.htm",
        weapon_ev: "30827-03.html",
        assemble_ev: "30827-06.html",
        second_ev: "30505-02.html",
        final_ev: "30827-09.html",
    },
];

/// Drive one "Help the …" quest end to end: level gate, weapon hand-in, 30
/// kill-drops assembling the artifact, the second NPC reading it, and the Pet
/// Ticket reward.
fn run_help_quest(p: HelpQuest) {
    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (p.weapon, "weapon", true),
            (p.piece, "piece", true),
            (p.artifact, "artifact", true),
            (p.ticket, "Pet Ticket", false),
        ],
    );
    register_npc_hp(&mut world, p.mob, "Monster", 30, 100.0);

    let start = NPC_OID;
    let second = NPC_OID + 1;
    add_test_npc(&mut world, start, p.start_npc, "Folk", 40, 100, 200, 0);
    add_test_npc(&mut world, second, p.second_npc, "Folk", 40, 100, 200, 0);

    let mut rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    set_level(&mut world, 3001, p.min_level - 1);
    let q = p.q;

    // --- Level gate: the refusal page carries no accept button. ---
    talk(&mut world, start, q);
    let refusal = served_any_html(&mut rx).expect("under-level greeting");
    assert!(
        !refusal.contains(p.accept),
        "{q}: under-level page offers no start: {refusal}"
    );
    set_level(&mut world, 3001, p.min_level);
    talk(&mut world, start, q);
    let intro = served_any_html(&mut rx).expect("intro");
    assert!(
        intro.contains(p.accept),
        "{q}: at-level intro offers start: {intro}"
    );

    // --- Accept, then hand over the requested weapon (cond 1 → 2). ---
    event(&mut world, start, q, p.accept);
    assert_eq!(quest_cond(&world, 3001, q), Some(1), "{q}: started");
    // F60: the reward event pays nothing before cond 5.
    event(&mut world, start, q, p.final_ev);
    assert_eq!(
        item_count(&world, 3001, p.ticket),
        0,
        "{q}: no early ticket"
    );
    assert_eq!(quest_cond(&world, 3001, q), Some(1), "{q}: still running");
    give_item(&mut world, 3001, 0x0044_1000, p.weapon, 1);
    event(&mut world, start, q, p.weapon_ev);
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(2),
        "{q}: weapon handed in → cond 2"
    );
    assert_eq!(
        item_count(&world, 3001, p.weapon),
        0,
        "{q}: weapon consumed"
    );

    // --- 30 kill-drops assemble the pieces (cond 2 → 3). ---
    let mut mob_oid = NPC_OID + 30;
    for _ in 0..30 {
        mob_oid += 1;
        add_test_npc(&mut world, mob_oid, p.mob, "Monster", 30, 110, 200, 0);
        npc::death::npc_do_die(&mut world, mob_oid, 3001);
    }
    assert_eq!(item_count(&world, 3001, p.piece), 30, "{q}: 30 pieces");
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(3),
        "{q}: 30th kill → cond 3"
    );
    // A 31st kill drops nothing more (only counts while on cond 2).
    mob_oid += 1;
    add_test_npc(&mut world, mob_oid, p.mob, "Monster", 30, 110, 200, 0);
    npc::death::npc_do_die(&mut world, mob_oid, 3001);
    assert_eq!(
        item_count(&world, 3001, p.piece),
        30,
        "{q}: no over-collection past cond 2"
    );

    // --- Assemble the artifact (cond 3 → 4), consuming the pieces. ---
    event(&mut world, start, q, p.assemble_ev);
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(4),
        "{q}: artifact assembled → cond 4"
    );
    assert_eq!(
        item_count(&world, 3001, p.artifact),
        1,
        "{q}: artifact granted"
    );
    assert_eq!(item_count(&world, 3001, p.piece), 0, "{q}: pieces consumed");

    // --- The second NPC reads the artifact (cond 4 → 5). ---
    event(&mut world, second, q, p.second_ev);
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(5),
        "{q}: artifact read → cond 5"
    );
    assert_eq!(
        item_count(&world, 3001, p.artifact),
        0,
        "{q}: artifact consumed"
    );

    // --- The reward: a Pet Ticket, and the quest completes. ---
    event(&mut world, start, q, p.final_ev);
    assert_eq!(
        item_count(&world, 3001, p.ticket),
        1,
        "{q}: Pet Ticket awarded"
    );
    assert!(quest_completed(&world, 3001, q), "{q}: completed on reward");
}

#[test]
fn the_help_quests_end_with_a_pet_ticket() {
    HELP_QUESTS.into_iter().for_each(run_help_quest);
}

// ---------------------------------------------------------------------------
// Formal Wear chain (Q33-Q37), Salvation's level-85 versions.
// ---------------------------------------------------------------------------

#[test]
fn quest_q00037_make_formal_wear() {
    const FORMAL_WEAR: i32 = 6408;
    const MYSTERIOUS_CLOTH: i32 = 7076;
    const JEWEL_BOX: i32 = 7077;
    const SEWING_KIT: i32 = 7078;
    const DRESS_SHOES_BOX: i32 = 7113;
    const BOX_OF_COOKIES: i32 = 7159;
    const ICE_WINE: i32 = 7160;
    const SIGNET_RING: i32 = 7164;
    let (alexis, leikar, jeremy, mist) = (NPC_OID, NPC_OID + 1, NPC_OID + 2, NPC_OID + 3);
    let (mut world, mut rx) = quest_world(
        85,
        &[
            (alexis, 30842),
            (leikar, 31520),
            (jeremy, 31521),
            (mist, 31627),
        ],
        &[
            (SIGNET_RING, "q", true),
            (ICE_WINE, "q", true),
            (BOX_OF_COOKIES, "q", true),
            (MYSTERIOUS_CLOTH, "q", true),
            (JEWEL_BOX, "q", true),
            (SEWING_KIT, "q", true),
            (DRESS_SHOES_BOX, "q", true),
            (FORMAL_WEAR, "reward", false),
        ],
    );
    let q = "Q00037_MakeFormalWear";
    let cond = |w: &World| quest_cond(w, 3001, q);

    // Level 84 is refused.
    set_level(&mut world, 3001, 84);
    talk(&mut world, alexis, q);
    let html = served_any_html(&mut rx).expect("greeting");
    assert!(!html.contains("30842-03.htm"), "under 85 refused: {html}");
    set_level(&mut world, 3001, 85);

    event(&mut world, alexis, q, "30842-03.htm");
    assert_eq!(cond(&world), Some(1));
    event(&mut world, leikar, q, "31520-02.html");
    assert_eq!(
        (cond(&world), item_count(&world, 3001, SIGNET_RING)),
        (Some(2), 1)
    );
    // Jeremy gives the Ice Wine; the ring stays until the end.
    event(&mut world, jeremy, q, "31521-02.html");
    assert_eq!(
        (cond(&world), item_count(&world, 3001, ICE_WINE)),
        (Some(3), 1)
    );
    event(&mut world, mist, q, "31627-02.html");
    assert_eq!(
        (cond(&world), item_count(&world, 3001, ICE_WINE)),
        (Some(4), 0)
    );
    event(&mut world, jeremy, q, "31521-05.html");
    assert_eq!(cond(&world), Some(5));
    event(&mut world, leikar, q, "31520-05.html");
    assert_eq!(cond(&world), Some(6));

    event(&mut world, leikar, q, "31520-08.html");
    assert_eq!(cond(&world), Some(6), "no components yet");
    give_item(&mut world, 3001, 0x0037_1000, MYSTERIOUS_CLOTH, 1);
    give_item(&mut world, 3001, 0x0037_2000, JEWEL_BOX, 1);
    give_item(&mut world, 3001, 0x0037_3000, SEWING_KIT, 1);
    event(&mut world, leikar, q, "31520-08.html");
    assert_eq!(cond(&world), Some(7));
    assert_eq!(
        item_count(&world, 3001, SEWING_KIT),
        0,
        "components consumed"
    );
    give_item(&mut world, 3001, 0x0037_4000, DRESS_SHOES_BOX, 1);
    event(&mut world, leikar, q, "31520-12.html");
    assert_eq!(item_count(&world, 3001, FORMAL_WEAR), 1, "Formal Wear made");
    assert_eq!(
        item_count(&world, 3001, SIGNET_RING),
        0,
        "quest items cleared"
    );
    assert!(quest_completed(&world, 3001, q));
}

/// Round 5: each of 37's step buttons answers at its own step. Java's last
/// one made the wear at cond 1 for a holder of the shoes box, and Jeremy's
/// cookie button moved the quest on from any step.
#[test]
fn quest_q00037_buttons_wait_for_their_step() {
    const FORMAL_WEAR: i32 = 6408;
    const DRESS_SHOES_BOX: i32 = 7113;
    const BOX_OF_COOKIES: i32 = 7159;
    const SIGNET_RING: i32 = 7164;
    let (alexis, leikar, jeremy) = (NPC_OID, NPC_OID + 1, NPC_OID + 2);
    let (mut world, _rx) = quest_world(
        85,
        &[(alexis, 30842), (leikar, 31520), (jeremy, 31521)],
        &[
            (SIGNET_RING, "q", true),
            (BOX_OF_COOKIES, "q", true),
            (DRESS_SHOES_BOX, "q", true),
            (FORMAL_WEAR, "reward", false),
        ],
    );
    let q = "Q00037_MakeFormalWear";
    talk(&mut world, alexis, q);
    event(&mut world, alexis, q, "30842-03.htm");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));

    give_item(&mut world, 3001, 0x0037_5000, DRESS_SHOES_BOX, 1);
    event(&mut world, leikar, q, "31520-12.html");
    assert_eq!(item_count(&world, 3001, FORMAL_WEAR), 0, "not at cond 1");
    assert_eq!(item_count(&world, 3001, DRESS_SHOES_BOX), 1);
    assert!(!quest_completed(&world, 3001, q));

    event(&mut world, jeremy, q, "31521-05.html");
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(1),
        "no skip to the cookies"
    );
    assert_eq!(item_count(&world, 3001, BOX_OF_COOKIES), 0);

    event(&mut world, leikar, q, "31520-02.html");
    event(&mut world, leikar, q, "31520-02.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(2));
    assert_eq!(item_count(&world, 3001, SIGNET_RING), 1, "one ring");
}

/// F59: Ferris wants the 180 Iron Ore and 360 Cokes his pages name, not ten
/// of each.
#[test]
fn quest_q00036_make_a_sewing_kit() {
    const IRON_GOLEM: i32 = 20566;
    const REINFORCED_IRON: i32 = 7163;
    const IRON_ORE: i32 = 36521;
    const COKES: i32 = 36561;
    const SEWING_KIT: i32 = 7078;
    let ferris = NPC_OID;
    let (mut world, _rx) = quest_world(
        85,
        &[(ferris, 30847)],
        &[
            (REINFORCED_IRON, "q", true),
            (IRON_ORE, "q", true),
            (COKES, "q", true),
            (SEWING_KIT, "reward", false),
        ],
    );
    register_npc_hp(&mut world, IRON_GOLEM, "Monster", 60, 100.0);
    let q = "Q00036_MakeASewingKit";
    // No prerequisite: Make Formal Wear need not be started.
    talk(&mut world, ferris, q);
    event(&mut world, ferris, q, "30847-03.htm");
    assert_eq!(quest_cond(&world, 3001, q), Some(1), "started");
    let mut mob = NPC_OID + 20;
    for _ in 0..5 {
        mob += 1;
        kill_mob_at(&mut world, mob, IRON_GOLEM, 60, 110, 200, 0);
    }
    assert_eq!(item_count(&world, 3001, REINFORCED_IRON), 5);
    assert_eq!(quest_cond(&world, 3001, q), Some(2));
    event(&mut world, ferris, q, "30847-06.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(3));
    give_item(&mut world, 3001, 0x0036_1000, IRON_ORE, 10);
    give_item(&mut world, 3001, 0x0036_2000, COKES, 10);
    event(&mut world, ferris, q, "30847-09.html");
    assert_eq!(
        item_count(&world, 3001, SEWING_KIT),
        0,
        "ten of each is not enough"
    );
    assert_eq!(item_count(&world, 3001, IRON_ORE), 10, "nothing taken");
    give_item(&mut world, 3001, 0x0036_3000, IRON_ORE, 170);
    give_item(&mut world, 3001, 0x0036_4000, COKES, 350);
    event(&mut world, ferris, q, "30847-09.html");
    assert_eq!(item_count(&world, 3001, SEWING_KIT), 1, "Sewing Kit made");
    assert_eq!(
        (
            item_count(&world, 3001, IRON_ORE),
            item_count(&world, 3001, COKES)
        ),
        (0, 0)
    );
    assert!(quest_completed(&world, 3001, q));
}

#[test]
fn quest_q00035_find_glittering_jewelry() {
    const ALLIGATOR: i32 = 20135;
    const ROUGH_JEWEL: i32 = 7162;
    const ACCESSORY_GEM: i32 = 36556;
    const IRON_ORE: i32 = 36521;
    const ARMOR_FRAGMENT: i32 = 36551;
    const JEWEL_BOX: i32 = 7077;
    let (ellie, felton) = (NPC_OID, NPC_OID + 1);
    let (mut world, _rx) = quest_world(
        85,
        &[(ellie, 30091), (felton, 30879)],
        &[
            (ROUGH_JEWEL, "q", true),
            (ACCESSORY_GEM, "q", true),
            (IRON_ORE, "q", true),
            (ARMOR_FRAGMENT, "q", true),
            (JEWEL_BOX, "reward", false),
        ],
    );
    register_npc_hp(&mut world, ALLIGATOR, "Monster", 60, 100.0);
    let q = "Q00035_FindGlitteringJewelry";
    talk(&mut world, ellie, q);
    event(&mut world, ellie, q, "30091-03.htm");
    event(&mut world, felton, q, "30879-02.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(2));
    let mut mob = NPC_OID + 20;
    for _ in 0..10 {
        mob += 1;
        kill_mob_at(&mut world, mob, ALLIGATOR, 60, 110, 200, 0);
    }
    assert_eq!(item_count(&world, 3001, ROUGH_JEWEL), 10);
    assert_eq!(quest_cond(&world, 3001, q), Some(3));
    event(&mut world, ellie, q, "30091-07.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(4));
    event(&mut world, ellie, q, "30091-11.html");
    assert_eq!(item_count(&world, 3001, JEWEL_BOX), 0, "no materials");
    give_item(&mut world, 3001, 0x0035_1000, IRON_ORE, 95);
    give_item(&mut world, 3001, 0x0035_2000, ACCESSORY_GEM, 385);
    give_item(&mut world, 3001, 0x0035_3000, ARMOR_FRAGMENT, 405);
    event(&mut world, ellie, q, "30091-11.html");
    assert_eq!(item_count(&world, 3001, JEWEL_BOX), 1, "Jewel Box made");
    assert_eq!(item_count(&world, 3001, ARMOR_FRAGMENT), 0);
    assert!(quest_completed(&world, 3001, q));
}

#[test]
fn quest_q00034_in_search_of_cloth() {
    const CORPSE_SPIDER: i32 = 23307;
    const SPINNERET: i32 = 7528;
    const SKEIN_OF_YARN: i32 = 7161;
    const ARMOR_FRAGMENT: i32 = 36551;
    const ACCESSORY_GEM: i32 = 36556;
    const MYSTERIOUS_CLOTH: i32 = 7076;
    let (radia, ralford, varan) = (NPC_OID, NPC_OID + 1, NPC_OID + 2);
    let (mut world, _rx) = quest_world(
        85,
        &[(radia, 30088), (ralford, 30165), (varan, 30294)],
        &[
            (SPINNERET, "q", true),
            (SKEIN_OF_YARN, "q", true),
            (ARMOR_FRAGMENT, "q", true),
            (ACCESSORY_GEM, "q", true),
            (MYSTERIOUS_CLOTH, "reward", false),
        ],
    );
    register_npc_hp(&mut world, CORPSE_SPIDER, "Monster", 85, 100.0);
    let q = "Q00034_InSearchOfCloth";
    talk(&mut world, radia, q);
    event(&mut world, radia, q, "30088-03.htm");
    event(&mut world, varan, q, "30294-02.html");
    event(&mut world, radia, q, "30088-06.html");
    event(&mut world, ralford, q, "30165-02.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(4));
    let mut mob = NPC_OID + 20;
    for _ in 0..10 {
        mob += 1;
        kill_mob_at(&mut world, mob, CORPSE_SPIDER, 85, 110, 200, 0);
    }
    assert_eq!(item_count(&world, 3001, SPINNERET), 10);
    assert_eq!(quest_cond(&world, 3001, q), Some(5));
    event(&mut world, ralford, q, "30165-05.html");
    assert_eq!(item_count(&world, 3001, SKEIN_OF_YARN), 1, "yarn spun");
    assert_eq!(quest_cond(&world, 3001, q), Some(6));
    event(&mut world, radia, q, "30088-10.html");
    assert_eq!(
        item_count(&world, 3001, MYSTERIOUS_CLOTH),
        0,
        "no materials"
    );
    give_item(&mut world, 3001, 0x0034_1000, ARMOR_FRAGMENT, 420);
    give_item(&mut world, 3001, 0x0034_2000, ACCESSORY_GEM, 750);
    event(&mut world, radia, q, "30088-10.html");
    assert_eq!(item_count(&world, 3001, MYSTERIOUS_CLOTH), 1, "cloth made");
    assert_eq!(item_count(&world, 3001, SKEIN_OF_YARN), 0);
    assert!(quest_completed(&world, 3001, q));
}

/// F57: once Ian has been paid (cond 5) he sends the player back to Woodley.
#[test]
fn quest_q00033_make_a_pair_of_dress_shoes() {
    const LEATHER: i32 = 36516;
    const THREAD: i32 = 36556;
    const ADENA: i32 = 57;
    const DRESS_SHOES_BOX: i32 = 7113;
    let (woodley, ian, leikar) = (NPC_OID, NPC_OID + 1, NPC_OID + 2);
    let (mut world, mut rx) = quest_world(
        85,
        &[(woodley, 30838), (ian, 30164), (leikar, 31520)],
        &[
            (LEATHER, "q", true),
            (THREAD, "q", true),
            (DRESS_SHOES_BOX, "reward", false),
        ],
    );
    let q = "Q00033_MakeAPairOfDressShoes";
    // No prerequisite.
    talk(&mut world, woodley, q);
    event(&mut world, woodley, q, "30838-03.htm");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));
    event(&mut world, leikar, q, "31520-02.html");
    event(&mut world, woodley, q, "30838-06.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(3));
    event(&mut world, ian, q, "30164-02.html");
    assert_eq!(item_count(&world, 3001, LEATHER), 0, "no sale without 300k");
    give_item(&mut world, 3001, 0x0033_1000, ADENA, 500_000);
    event(&mut world, ian, q, "30164-02.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(5));
    assert_eq!(
        (
            item_count(&world, 3001, LEATHER),
            item_count(&world, 3001, THREAD)
        ),
        (360, 90)
    );
    assert_eq!(item_count(&world, 3001, ADENA), 200_000);
    drain(&mut rx);
    talk(&mut world, ian, q);
    let html = served_any_html(&mut rx).expect("Ian's page");
    assert!(html.contains("haven't seen Mr. Woodley"), "{html}");

    event(&mut world, woodley, q, "30838-13.html");
    assert_eq!(item_count(&world, 3001, DRESS_SHOES_BOX), 1);
    assert_eq!(item_count(&world, 3001, ADENA), 0, "200k to Woodley");
    assert!(quest_completed(&world, 3001, q));
}

/// The Name of Evil - 1 (125): the Primeval Isle letter-puzzle story quest.
/// Drives the Q124 prereq gate, the claw/bone grind, and all three Kaimu
/// pillar puzzles through to the Epitaph of Wisdom and completion.
#[test]
fn quest_q00125_the_name_of_evil_1() {
    const MUSHIKA: i32 = 32114;
    const KARAKAWEI: i32 = 32117;
    const ULU: i32 = 32119;
    const BALU: i32 = 32120;
    const CHUTA: i32 = 32121;
    const CLAW: i32 = 8779;
    const BONE: i32 = 8780;
    const EPITAPH: i32 = 8781;
    const GAZKH_FRAGMENT: i32 = 8782;
    const ORNITHO: i32 = 22200; // 661 claw chance
    const DEINO: i32 = 22203; // 651 bone chance

    let mushika = NPC_OID;
    let karakawei = NPC_OID + 1;
    let ulu = NPC_OID + 2;
    let balu = NPC_OID + 3;
    let chuta = NPC_OID + 4;
    let (mut world, mut rx) = quest_world(
        78,
        &[
            (mushika, MUSHIKA),
            (karakawei, KARAKAWEI),
            (ulu, ULU),
            (balu, BALU),
            (chuta, CHUTA),
        ],
        &[
            (CLAW, "q", true),
            (BONE, "q", true),
            (EPITAPH, "q", true),
            (GAZKH_FRAGMENT, "q", true),
        ],
    );
    for id in [ORNITHO, DEINO] {
        register_npc_hp(&mut world, id, "Monster", 78, 100.0);
    }
    let q = "Q00125_TheNameOfEvil1";

    // Prereq: Meeting the Elroki (124) must be complete. (Talking creates a
    // CREATED state but does not start the quest.)
    talk(&mut world, mushika, q);
    complete_quest(&mut world, 3001, "Q00124_MeetingTheElroki");

    // Accept → Gazkh Fragment → Karakawei sends hunting.
    event(&mut world, mushika, q, "32114-05.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));
    event(&mut world, mushika, q, "32114-08.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(2));
    assert_eq!(
        item_count(&world, 3001, GAZKH_FRAGMENT),
        1,
        "Gazkh Fragment"
    );
    event(&mut world, karakawei, q, "32117-09.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(3));

    // Grind 2 claws + 2 bones (forced drops) → cond 4.
    let mut mob = NPC_OID + 20;
    for id in [ORNITHO, ORNITHO, DEINO, DEINO] {
        mob += 1;
        kill_mob_at(&mut world, mob, id, 78, 110, 200, 0); // roll(1000)==0 < chance → drop
    }
    assert_eq!(item_count(&world, 3001, CLAW), 2, "2 claws");
    assert_eq!(item_count(&world, 3001, BONE), 2, "2 bones");
    assert_eq!(quest_cond(&world, 3001, q), Some(4), "materials → cond 4");

    // Karakawei takes the materials; then sends to the pillars.
    talk(&mut world, karakawei, q); // cond 4: consumes claws+bones
    assert_eq!(item_count(&world, 3001, CLAW), 0, "claws consumed");
    event(&mut world, karakawei, q, "32117-15.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(5));

    // The puzzle sets the "Memo" quest var only on the full correct word.
    let memo = |w: &World| quest_var_int(w, 3001, q, "Memo");
    // A wrong Ulu attempt (skip letters) does not solve it.
    event(&mut world, ulu, q, "T_One");
    event(&mut world, ulu, q, "U_One"); // T and U set, but not E/P → fail
    assert_eq!(memo(&world), 0, "an incomplete word is rejected");
    let _ = drain(&mut rx);

    // Ulu Kaimu puzzle T-E-P-U → solves, then cond 6.
    event(&mut world, ulu, q, "T_One");
    event(&mut world, ulu, q, "E_One");
    event(&mut world, ulu, q, "P_One");
    event(&mut world, ulu, q, "U_One"); // solves → Memo set
    assert_eq!(memo(&world), 1, "the full word is accepted");
    event(&mut world, ulu, q, "32119-18.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(6), "Ulu solved → cond 6");

    // Balu Kaimu puzzle T-O-O2-N → cond 7.
    event(&mut world, balu, q, "T_Two");
    event(&mut world, balu, q, "O_Two");
    event(&mut world, balu, q, "O2_Two");
    event(&mut world, balu, q, "N_Two");
    event(&mut world, balu, q, "32120-17.html");
    assert_eq!(quest_cond(&world, 3001, q), Some(7), "Balu solved → cond 7");

    // Chuta Kaimu puzzle W-A-G-U → Epitaph, cond 8.
    event(&mut world, chuta, q, "W_Three");
    event(&mut world, chuta, q, "A_Three");
    event(&mut world, chuta, q, "G_Three");
    event(&mut world, chuta, q, "U_Three");
    event(&mut world, chuta, q, "32121-18.html"); // Gazkh → Epitaph of Wisdom
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(8),
        "Chuta solved → cond 8"
    );
    assert_eq!(item_count(&world, 3001, EPITAPH), 1, "Epitaph of Wisdom");
    assert_eq!(
        item_count(&world, 3001, GAZKH_FRAGMENT),
        0,
        "Gazkh consumed"
    );

    // Mushika completes the quest for the Epitaph.
    talk(&mut world, mushika, q);
    assert!(quest_completed(&world, 3001, q), "completed at Mushika");
}

/// The Name of Evil - 2 (126): the level-77 conclusion — the singing Kaimu
/// ladder, the three-melody Warrior's Grave puzzle, and the reward. Completing
/// it is what unlocks Q641 Attack Sailren.
#[test]
fn quest_q00126_the_name_of_evil_2() {
    const ASAMAH: i32 = 32115;
    const ULU: i32 = 32119;
    const BALU: i32 = 32120;
    const CHUTA: i32 = 32121;
    const GRAVE: i32 = 32122;
    const STATUE: i32 = 32109;
    const MUSHIKA: i32 = 32114;
    const GAZKH_FRAGMENT: i32 = 8782;
    const BONE_POWDER: i32 = 8783;
    const ENCHANT_WEAPON_A: i32 = 729;

    let asamah = NPC_OID;
    let ulu = NPC_OID + 1;
    let balu = NPC_OID + 2;
    let chuta = NPC_OID + 3;
    let grave = NPC_OID + 4;
    let statue = NPC_OID + 5;
    let mushika = NPC_OID + 6;
    let (mut world, _rx) = quest_world(
        78,
        &[
            (asamah, ASAMAH),
            (ulu, ULU),
            (balu, BALU),
            (chuta, CHUTA),
            (grave, GRAVE),
            (statue, STATUE),
            (mushika, MUSHIKA),
        ],
        &[
            (GAZKH_FRAGMENT, "q", true),
            (BONE_POWDER, "q", true),
            (ENCHANT_WEAPON_A, "reward", false),
        ],
    );
    let q = "Q00126_TheNameOfEvil2";
    let cond = |w: &World| quest_cond(w, 3001, q);

    // Prereq: The Name of Evil - 1 (125) complete.
    talk(&mut world, asamah, q);
    complete_quest(&mut world, 3001, "Q00125_TheNameOfEvil1");

    // Accept and walk the singing-Kaimu ladder (cond 1 → 11).
    event(&mut world, asamah, q, "32115-1.html");
    assert_eq!(cond(&world), Some(1));
    for (npc, e, expect) in [
        (asamah, "32115-1b.html", 2),
        (ulu, "32119-3.html", 3),
        (ulu, "32119-4.html", 4),
        (ulu, "32119-5.html", 5),
        (balu, "32120-3.html", 6),
        (balu, "32120-4.html", 7),
        (balu, "32120-5.html", 8),
        (chuta, "32121-3.html", 9),
        (chuta, "32121-4.html", 10),
        (chuta, "32121-5.html", 11),
    ] {
        event(&mut world, npc, q, e);
        assert_eq!(cond(&world), Some(expect), "advance via {e}");
    }
    assert_eq!(
        item_count(&world, 3001, GAZKH_FRAGMENT),
        1,
        "Gazkh Fragment from Chuta"
    );

    // Warrior's Grave: talking advances to cond 12, then to the melodies.
    talk(&mut world, grave, q); // cond 11 → 12
    assert_eq!(cond(&world), Some(12));
    event(&mut world, grave, q, "32122-3.html"); // → 13
    event(&mut world, grave, q, "32122-4.html"); // → 14
    assert_eq!(cond(&world), Some(14), "at the first melody");

    // Melody 1 rejects an incomplete tune, accepts the full one.
    event(&mut world, grave, q, "DO_One");
    event(&mut world, grave, q, "FA2_One"); // DO + FA2 only → fail
    assert_eq!(cond(&world), Some(14), "an incomplete melody is rejected");
    for note in ["DO_One", "MI_One", "FA_One", "SOL_One", "FA2_One"] {
        event(&mut world, grave, q, note);
    }
    assert_eq!(cond(&world), Some(15), "melody 1 → cond 15");
    // Melody 2.
    for note in ["FA_Two", "SOL_Two", "TI_Two", "SOL2_Two", "FA2_Two"] {
        event(&mut world, grave, q, note);
    }
    assert_eq!(cond(&world), Some(16), "melody 2 → cond 16");
    // Melody 3.
    for note in [
        "SOL_Three",
        "FA_Three",
        "MI_Three",
        "FA2_Three",
        "MI2_Three",
    ] {
        event(&mut world, grave, q, note);
    }
    assert_eq!(cond(&world), Some(17), "melody 3 → cond 17");

    // The grave raises the Bone Powder; on to the statue and back.
    event(&mut world, grave, q, "32122-7.html");
    assert_eq!(
        item_count(&world, 3001, BONE_POWDER),
        1,
        "Bone Powder raised"
    );
    event(&mut world, grave, q, "32122-8.html"); // → 18
    // F65: past cond 17 a replayed powder bypass gives nothing.
    event(&mut world, grave, q, "32122-7.html");
    assert_eq!(item_count(&world, 3001, BONE_POWDER), 1, "no second powder");
    event(&mut world, statue, q, "32109-2.html"); // → 19
    event(&mut world, statue, q, "32109-3.html"); // → 20, takes Bone Powder
    assert_eq!(item_count(&world, 3001, BONE_POWDER), 0, "Bone Powder read");
    event(&mut world, asamah, q, "32115-4.html"); // → 21
    event(&mut world, asamah, q, "32115-5.html"); // → 22
    event(&mut world, mushika, q, "32114-2.html"); // → 23
    assert_eq!(cond(&world), Some(23));

    // Mushika's reward completes the chain.
    event(&mut world, mushika, q, "32114-3.html");
    assert_eq!(
        item_count(&world, 3001, ENCHANT_WEAPON_A),
        1,
        "A-grade Weapon Enchant"
    );
    assert!(
        quest_completed(&world, 3001, q),
        "The Name of Evil - 2 complete"
    );
    // F65: the completed quest's reward bypass can't be replayed.
    let adena = item_count(&world, 3001, 57);
    event(&mut world, mushika, q, "32114-3.html");
    assert_eq!(
        item_count(&world, 3001, ENCHANT_WEAPON_A),
        1,
        "no second scroll"
    );
    assert_eq!(item_count(&world, 3001, 57), adena, "no second payout");
}

/// An Obvious Lie (32): Maximilian → Gentler's map → Miki → farm 20 Medicinal
/// Herbs from Alligators → hand over herbs, Spirit Ore, and Thread + Suede for
/// a pair of Cat Ears.
#[test]
fn quest_q00032_an_obvious_lie() {
    const MAXIMILIAN: i32 = 30120;
    const GENTLER: i32 = 30094;
    const MIKI: i32 = 31706;
    const ALLIGATOR: i32 = 20135;
    const MAP_OF_GENTLER: i32 = 7165;
    const MEDICINAL_HERB: i32 = 7166;
    const SPIRIT_ORE: i32 = 3031;
    const ARMOR_FRAGMENTS: i32 = 36551;
    const GEMS: i32 = 36556;
    const CAT_EARS: i32 = 6843;

    let mut items: Vec<(i32, &str, bool)> = [
        MAP_OF_GENTLER,
        MEDICINAL_HERB,
        SPIRIT_ORE,
        ARMOR_FRAGMENTS,
        GEMS,
    ]
    .iter()
    .map(|&i| (i, "q", true))
    .collect();
    items.push((CAT_EARS, "ears", false));
    let maximilian = NPC_OID;
    let gentler = NPC_OID + 1;
    let miki = NPC_OID + 2;
    let (mut world, _rx) = quest_world(
        46,
        &[(maximilian, MAXIMILIAN), (gentler, GENTLER), (miki, MIKI)],
        &items,
    );
    register_npc_hp(&mut world, ALLIGATOR, "Monster", 46, 100.0);
    let q = "Q00032_AnObviousLie";
    let cond = |w: &World| quest_cond(w, 3001, q);

    // Accept → Gentler's map → Miki takes it (cond 3).
    talk(&mut world, maximilian, q);
    event(&mut world, maximilian, q, "30120-02.html");
    assert_eq!(cond(&world), Some(1), "started");
    event(&mut world, gentler, q, "30094-02.html");
    assert_eq!(cond(&world), Some(2));
    assert_eq!(item_count(&world, 3001, MAP_OF_GENTLER), 1, "map given");
    event(&mut world, miki, q, "31706-02.html");
    assert_eq!(cond(&world), Some(3));
    assert_eq!(
        item_count(&world, 3001, MAP_OF_GENTLER),
        0,
        "map surrendered"
    );

    // Farm 20 Medicinal Herbs from Alligators → cond 4.
    let mut mob = NPC_OID + 20;
    for _ in 0..20 {
        mob += 1;
        kill_mob_at(&mut world, mob, ALLIGATOR, 46, 110, 200, 0); // give_item_randomly → drop
    }
    assert_eq!(item_count(&world, 3001, MEDICINAL_HERB), 20, "20 herbs");
    assert_eq!(cond(&world), Some(4), "20th herb → cond 4");

    // Gentler takes the herbs (cond 5), then Spirit Ore (cond 6).
    event(&mut world, gentler, q, "30094-06.html");
    assert_eq!(cond(&world), Some(5));
    assert_eq!(
        item_count(&world, 3001, MEDICINAL_HERB),
        0,
        "herbs consumed"
    );
    give_item(&mut world, 3001, 0x0032_1000, SPIRIT_ORE, 500);
    event(&mut world, gentler, q, "30094-09.html");
    assert_eq!(cond(&world), Some(6));
    assert_eq!(
        item_count(&world, 3001, SPIRIT_ORE),
        0,
        "spirit ore consumed"
    );

    // Miki (cond 7), Gentler (cond 8).
    event(&mut world, miki, q, "31706-05.html");
    assert_eq!(cond(&world), Some(7));
    event(&mut world, gentler, q, "30094-12.html");
    assert_eq!(cond(&world), Some(8));

    // Without Armor Fragments + Gems (Salvation's materials), no ears.
    event(&mut world, gentler, q, "cat");
    assert_eq!(
        item_count(&world, 3001, CAT_EARS),
        0,
        "no ears without materials"
    );
    // With them, the Cat Ears are crafted and the quest completes.
    give_item(&mut world, 3001, 0x0032_2000, ARMOR_FRAGMENTS, 70);
    give_item(&mut world, 3001, 0x0032_3000, GEMS, 144);
    event(&mut world, gentler, q, "cat");
    assert_eq!(item_count(&world, 3001, CAT_EARS), 0, "one gem short");
    give_item(&mut world, 3001, 0x0032_4000, GEMS, 1);
    event(&mut world, gentler, q, "cat");
    assert_eq!(item_count(&world, 3001, CAT_EARS), 1, "Cat Ears crafted");
    assert_eq!(
        (
            item_count(&world, 3001, ARMOR_FRAGMENTS),
            item_count(&world, 3001, GEMS)
        ),
        (0, 0),
        "materials consumed"
    );
    assert!(quest_completed(&world, 3001, q), "one-time quest completes");
}
