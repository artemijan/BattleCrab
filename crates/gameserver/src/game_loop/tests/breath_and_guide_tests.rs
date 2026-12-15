//! The Adventurers' Guide (`ai/others/AdventurersGuide`) and the Black Judge
//! (`ai/others/BlackJudge`): newbie buffs and weakening Shilen's Breath.

use super::*;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::combat::death::shilens_breath;
use crate::game_loop::quests;
use crate::model::components::player::LastFolkNpc;

const PLAYER: i32 = 7521;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);
const GUIDE: i32 = 32327;
const BLACK_JUDGE: i32 = 30981;
const HUMAN: i32 = 0;
const WARRIOR_CLASS: i32 = 1;
const GLADIATOR: i32 = 2;

fn world_with(npc_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let mut chr = dummy_char(PLAYER, "Seeker");
    (chr.x, chr.y, chr.z) = SPOT;
    let bundle = Player::from_char(&world.data, &chr);
    let rx = ingame_bundle(&mut world, 1, vec![], bundle);
    set_level_race_class(&mut world, PLAYER, 30, HUMAN, WARRIOR_CLASS);
    let npc =
        game_loop::npc::spawn_npc_at(&mut world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0).unwrap();
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    (world, rx, npc)
}

fn event(world: &mut World, npc: i32, script: &str, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script} {event}")),
    );
}

fn breathe(world: &mut World, levels: i32) {
    for _ in 0..levels {
        shilens_breath::increase(world, PLAYER);
    }
}

/// F96: the judge's "weaken" really leaves level 2. Java applies level 2 on
/// top, and the irreplaceable breath kept the higher level in force.
#[test]
fn the_black_judge_weakens_a_breath_of_three_or_more_to_two() {
    let (mut world, mut rx, judge) = world_with(BLACK_JUDGE);
    let page = |name: &str| dist_page(&format!("data/scripts/ai/others/BlackJudge/{name}"), judge);
    quests::notify_first_talk(&mut world, 1, PLAYER, judge, BLACK_JUDGE);
    assert_eq!(served_html(&mut rx), Some(page("30981.html")));

    breathe(&mut world, 2);
    event(&mut world, judge, "BlackJudge", "weakenBreath");
    assert_eq!(served_html(&mut rx), Some(page("30981-02.html")));
    assert_eq!(shilens_breath::level(&world, PLAYER), 2);

    breathe(&mut world, 2);
    assert_eq!(shilens_breath::level(&world, PLAYER), 4);
    event(&mut world, judge, "BlackJudge", "weakenBreath");
    assert_eq!(served_html(&mut rx), Some(page("30981-01.html")));
    assert_eq!(shilens_breath::level(&world, PLAYER), 2);
}

#[test]
fn the_guide_buffs_a_first_class_adventurer_and_blesses_them_under_40() {
    let (mut world, mut rx, guide) = world_with(GUIDE);
    let page = |name: &str| {
        dist_page(
            &format!("data/scripts/ai/others/AdventurersGuide/{name}"),
            guide,
        )
    };
    quests::notify_first_talk(&mut world, 1, PLAYER, guide, GUIDE);
    assert_eq!(served_html(&mut rx), Some(page("32327.html")));

    event(&mut world, guide, "AdventurersGuide", "warrior");
    for id in [15642, 15643, 15644, 15645, 15651, 15652, 15653, 15649, 5182] {
        assert!(has_buff(&world, PLAYER, id), "buff {id}");
    }
    assert!(!has_buff(&world, PLAYER, 15648), "only the chosen harmony");

    // Past 94: no buffs.
    set_level_race_class(&mut world, PLAYER, 95, HUMAN, GLADIATOR);
    drain(&mut rx);
    event(&mut world, guide, "AdventurersGuide", "knight");
    assert_eq!(served_html(&mut rx), Some(page("guide-noBuffs.html")));
    assert!(!has_buff(&world, PLAYER, 15648));
}

#[test]
fn the_guide_skips_the_blessing_past_the_first_class() {
    let (mut world, _rx, guide) = world_with(GUIDE);
    set_level_race_class(&mut world, PLAYER, 30, HUMAN, GLADIATOR);
    event(&mut world, guide, "AdventurersGuide", "wizard");
    assert!(has_buff(&world, PLAYER, 15650));
    assert!(
        !has_buff(&world, PLAYER, 5182),
        "a 2nd-class character is not blessed"
    );
}

#[test]
fn the_guide_weakens_the_breath_too() {
    let (mut world, mut rx, guide) = world_with(GUIDE);
    let page = |name: &str| {
        dist_page(
            &format!("data/scripts/ai/others/AdventurersGuide/{name}"),
            guide,
        )
    };
    event(&mut world, guide, "AdventurersGuide", "weakenBreath");
    assert_eq!(served_html(&mut rx), Some(page("guide-noBreath.html")));
    breathe(&mut world, 5);
    event(&mut world, guide, "AdventurersGuide", "weakenBreath");
    assert_eq!(served_html(&mut rx), Some(page("guide-cleanedBreath.html")));
    assert_eq!(shilens_breath::level(&world, PLAYER), 2);
}
