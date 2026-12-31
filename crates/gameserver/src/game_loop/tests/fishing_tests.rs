//! What `CharInfo` tells of a fisher.

use super::*;
use crate::game_loop::character::player_info::char_info_state;
use data::model::components::player::FishingSession;

const PLAYER: i32 = 9100;

/// `CharInfo`'s fishing block: the last bob after the line is in, flag 0;
/// zeros for somebody who never fished.
#[test]
fn char_info_keeps_the_last_bob() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let state = char_info_state(&world, PLAYER);
    assert_eq!(state.fishing_bait, (0, 0, 0), "never fished");

    world.objects.add_components(
        &PLAYER,
        FishingSession {
            is_fishing: false,
            bait_x: 10,
            bait_y: 20,
            bait_z: -30,
            ..Default::default()
        },
    );
    let state = char_info_state(&world, PLAYER);
    assert!(!state.is_fishing);
    assert_eq!(state.fishing_bait, (10, 20, -30));
}
