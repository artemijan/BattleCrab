//! Saving Santa: what the turkey says.

use super::seasonal_event_tests::{ME, begin, setup_at};
use super::*;

/// Saving Santa: a first or second lost round has the turkey say one of the
/// four lines Java's comment names, "Have you done nothing but
/// rock-paper-scissors??" (1800730) among them.
#[test]
fn the_turkeys_lost_round_lines_are_the_four() {
    const THOMAS: i32 = 13183;
    const PLAYERS_CHOICE: i32 = 23019;
    const WINS: i32 = 23022;
    let (mut world, _db, mut rx) = setup_at(118_035, -126_003, -2585);
    begin(&mut world, "SavingSanta");
    advance_ticks(&mut world, 12);
    let thomas = world.npcs_with_id(THOMAS)[0];
    // Rock against his scissors: a win for the player.
    let rock = world
        .data
        .skill_data
        .get(PLAYERS_CHOICE, 2)
        .cloned()
        .unwrap();
    game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &rock);
    world.saving_santa.set_choice(1);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    drain(&mut rx);
    let mut heard = std::collections::BTreeSet::new();
    for _ in 0..60 {
        game_loop::skills::effects::handle_buff_expire(&mut world, ME, WINS);
        game_loop::quests::notify_spell_finished(&mut world, thomas, THOMAS, 6100, thomas);
        let out = drain(&mut rx);
        for line in 1_800_718..=1_800_747 {
            if says(&out, line) {
                heard.insert(line);
            }
        }
    }
    let four: std::collections::BTreeSet<i32> = (1_800_727..=1_800_730).collect();
    assert_eq!(heard, four);
}
