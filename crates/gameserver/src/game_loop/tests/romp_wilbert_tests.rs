//! Romp's bingo, Stolen Dignity (386), and Wilbert's card game, Seductive
//! Whispers (663).

use super::talking_island_tests::{PLAYER, event, npc_here, talk, ti_world};
use super::*;

const Q386: &str = "Q00386_StolenDignity";
const Q663: &str = "Q00663_SeductiveWhispers";
const ROMP: i32 = 30843;
const WILBERT: i32 = 30846;
const ORE: i32 = 6363;
const SPIRIT_BEAD: i32 = 8766;
const PARTS: [i32; 33] = [
    5529, 5532, 5533, 5534, 5535, 5536, 5537, 5538, 5539, 5541, 5542, 5543, 5544, 5545, 5546, 5547,
    5548, 8331, 8341, 8342, 8349, 8346, 8712, 8713, 8714, 8715, 8716, 8717, 8718, 8719, 8720, 8721,
    8722,
];

fn var(world: &World, quest: &str, name: &str) -> Option<String> {
    world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .and_then(|q| q.0.get(quest).and_then(|qs| qs.vars.get(name).cloned()))
}

fn parts(world: &World) -> i64 {
    PARTS.iter().map(|&p| item_count(world, PLAYER, p)).sum()
}

/// Deals a board and names the numbers in `cells`, in order: the first by
/// 10–18, the next four by 19–27, the sixth by 55–63.
fn play_board(world: &mut World, romp: i32, cells: [usize; 6]) {
    event(world, romp, Q386, "8");
    let numbers: Vec<i32> = var(world, Q386, "numbers")
        .expect("a dealt board")
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect();
    for (i, &cell) in cells.iter().enumerate() {
        let n = numbers[cell];
        let base = match i {
            0 => 9,
            5 => 54,
            _ => 18,
        };
        event(world, romp, Q386, &(base + n).to_string());
    }
}

/// F186: no start under 58, no board without a deal. Three lines pay four
/// parts; no line at all pays ten.
#[test]
fn q386_stolen_dignity() {
    let (mut world, _rx) = ti_world(57);
    let romp = npc_here(&mut world, ROMP);
    talk(&mut world, romp, Q386);
    event(&mut world, romp, Q386, "QUEST_ACCEPTED");
    assert!(!quest_started(&world, PLAYER, Q386), "F186: level 58");
    set_level(&mut world, PLAYER, 58);
    event(&mut world, romp, Q386, "QUEST_ACCEPTED");
    assert!(quest_started(&world, PLAYER, Q386));
    event(&mut world, romp, Q386, "12");
    assert!(
        var(&world, Q386, "selected").is_none(),
        "F186: no board, no pick"
    );

    give_item(&mut world, PLAYER, 900_001, ORE, 200);
    // Row one, column one and the 2-4-6 diagonal.
    play_board(&mut world, romp, [0, 1, 2, 3, 4, 6]);
    assert_eq!(parts(&world), 4);
    // Six cells on no line.
    play_board(&mut world, romp, [0, 1, 3, 5, 7, 8]);
    assert_eq!(parts(&world), 14);
    assert_eq!(item_count(&world, PLAYER, ORE), 0);
    event(&mut world, romp, Q386, "8");
    assert_eq!(parts(&world), 14, "no ore, no deal");
}

/// F187: draws need a paid game; each player keeps their own. A real game
/// is played until the player wins one and takes the prize, or until 30
/// games are lost.
#[test]
fn q663_seductive_whispers() {
    let (mut world, _rx) = ti_world(50);
    let wilbert = npc_here(&mut world, WILBERT);
    talk(&mut world, wilbert, Q663);
    event(&mut world, wilbert, Q663, "30846-03.htm");
    assert!(quest_started(&world, PLAYER, Q663));
    event(&mut world, wilbert, Q663, "30846-16.html");
    assert!(
        var(&world, Q663, "playerCard").is_none(),
        "F187: no game, no draw"
    );

    give_item(&mut world, PLAYER, 900_002, SPIRIT_BEAD, 1500);
    let mut won = false;
    'games: for _ in 0..30 {
        event(&mut world, wilbert, Q663, "30846-15.html");
        assert_eq!(var(&world, Q663, "game").as_deref(), Some("real"));
        for _ in 0..30 {
            event(&mut world, wilbert, Q663, "30846-16.html");
            if var(&world, Q663, "winCount").as_deref() == Some("1") {
                let adena = item_count(&world, PLAYER, 57);
                event(&mut world, wilbert, Q663, "30846-20.html");
                assert!(item_count(&world, PLAYER, 57) > adena, "one win pays");
                assert!(var(&world, Q663, "game").is_none());
                won = true;
                break 'games;
            }
            event(&mut world, wilbert, Q663, "30846-17.html");
            if var(&world, Q663, "game").is_none() {
                continue 'games;
            }
        }
        panic!("a game ends within 30 rounds");
    }
    assert!(won, "a win in 30 games");
}
