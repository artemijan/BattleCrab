//! What the quest robot ([`super::quest_robot_tests`]) cannot do by itself:
//! the quests that go through an instance or wait for a skill, an agathion or
//! a raid's corpse, and that the engine really tells the quests of a line on
//! the world channel, of learned abilities and of a siege's end.

use super::talking_island_tests::{PLAYER, SPOT, complete, kill, npc_here, ti_world};
use super::tauti_tests::{RAID, alive, give_quest, raid};
use super::*;
use crate::game_loop::quests::notify_skill_see;
use crate::game_loop::space::instances::instance_of_for_test as instance_of;
use crate::game_loop::space::position::set_position;

const NOBLESSE: &str = "Q10369_NoblesseSoulTesting";
const GOOD_TIME: &str = "Q10376_BloodyGoodTime";
const CHAINS: &str = "Q00500_BrothersBoundInChains";

fn hold(world: &World, item: i32) -> i64 {
    item_count(world, PLAYER, item)
}

/// A world with `quest` at `step`.
fn at_step(level: i32, quest: &str, step: &str) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(level);
    give_quest(&mut world, PLAYER, quest, step);
    (world, rx)
}

/// The same, with a subclass under way.
fn noble_at(step: &str) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = at_step(85, NOBLESSE, step);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .class_index = 1;
    (world, rx)
}

/// Up to `npc`, to speak with it.
fn go_to(world: &mut World, npc: i32) {
    let spot = game_loop::space::position::pos_of(world, npc).unwrap();
    set_position(world, PLAYER, (spot.0, spot.1, spot.2));
}

/// The player uses `skill` on `npc`.
fn use_on(world: &mut World, npc_id: i32, skill: i32) {
    let npc = npc_here(world, npc_id);
    notify_skill_see(world, PLAYER, npc, npc_id, skill, 1, &[npc], false);
}

#[test]
fn a_noble_fills_the_bottle_gathers_fire_and_plants_the_tree() {
    let (mut world, mut rx) = noble_at("6");
    use_on(&mut world, 27_484, 9443);
    assert_eq!(
        quest_cond(&world, PLAYER, NOBLESSE),
        Some(7),
        "the bottle is full"
    );
    drain(&mut rx);

    give_quest(&mut world, PLAYER, NOBLESSE, "10");
    for energy in 1..=5 {
        assert_eq!(quest_cond(&world, PLAYER, NOBLESSE), Some(10));
        use_on(&mut world, 33_735, 9442);
        assert_eq!(hold(&world, 34_891), energy);
    }
    assert_eq!(
        quest_cond(&world, PLAYER, NOBLESSE),
        Some(11),
        "five energies of fire"
    );

    give_quest(&mut world, PLAYER, NOBLESSE, "16");
    use_on(&mut world, 19_293, 9444);
    assert_eq!(
        quest_cond(&world, PLAYER, NOBLESSE),
        Some(17),
        "the tree is planted"
    );
    assert_eq!(hold(&world, 34_962), 1);
}

#[test]
fn evas_avatar_waits_in_the_hidden_space_and_makes_the_noble() {
    let (mut world, _rx) = noble_at("14");
    let cerenas = npc_here(&mut world, 31_281);
    talk(&mut world, cerenas, NOBLESSE);
    let inside = instance_of(&world, PLAYER);
    assert!(inside > 0, "let in");
    assert_eq!(quest_cond(&world, PLAYER, NOBLESSE), Some(15));
    let avatar = alive(&world, inside, 33_686)[0];
    go_to(&mut world, avatar);
    talk(&mut world, avatar, NOBLESSE);
    event(&mut world, avatar, NOBLESSE, "33686-06.html");
    assert_eq!(quest_cond(&world, PLAYER, NOBLESSE), Some(16));
    assert_eq!(hold(&world, 34_961), 1, "the helping seed");

    let (mut world, _rx) = noble_at("17");
    let cerenas = npc_here(&mut world, 31_281);
    event(&mut world, cerenas, "EvasHiddenSpace", "enterInstance");
    assert_eq!(quest_cond(&world, PLAYER, NOBLESSE), Some(18));
    let inside = instance_of(&world, PLAYER);
    let avatar = alive(&world, inside, 33_686)[0];
    go_to(&mut world, avatar);
    talk(&mut world, avatar, NOBLESSE);
    assert!(quest_completed(&world, PLAYER, NOBLESSE));
    let player = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert!(player.is_noble && !player.is_exalted);
    assert_eq!(hold(&world, 7694), 1, "the tiara");
}

#[test]
fn the_advent_of_delusion_moves_the_quest_only_in_its_turn() {
    let (mut world, _rx) = at_step(85, GOOD_TIME, "1");
    let casca = npc_here(&mut world, 32_139);
    event(&mut world, casca, "AdventOfDelusion", "enterInstance");
    assert_eq!(instance_of(&world, PLAYER), 0, "not asked for yet");

    give_quest(&mut world, PLAYER, GOOD_TIME, "2");
    event(&mut world, casca, "AdventOfDelusion", "enterInstance");
    let inside = instance_of(&world, PLAYER);
    assert!(inside > 0);
    assert_eq!(quest_cond(&world, PLAYER, GOOD_TIME), Some(3));
    let casca = alive(&world, inside, 32_139)[0];
    go_to(&mut world, casca);
    event(&mut world, casca, "AdventOfDelusion", "exitInstance");
    assert_eq!(
        quest_cond(&world, PLAYER, GOOD_TIME),
        Some(3),
        "F237: the vein lives"
    );

    let vein = alive(&world, inside, 27_481)[0];
    game_loop::npc::death::npc_do_die(&mut world, vein, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, GOOD_TIME), Some(4));
    event(&mut world, casca, "AdventOfDelusion", "exitInstance");
    assert_eq!(quest_cond(&world, PLAYER, GOOD_TIME), Some(5));
    assert_eq!(instance_of(&world, PLAYER), 0, "and out");
}

#[test]
fn a_sin_eater_turns_kills_into_penitence() {
    use crate::game_loop::skills::cubic::{summon_agathion, unsummon_agathion};
    let (mut world, _rx) = at_step(85, CHAINS, "1");
    world.force_rolls([0; 64]);
    kill(&mut world, 20_120);
    assert_eq!(hold(&world, 36_077), 0, "nobody watches");

    summon_agathion(&mut world, PLAYER, 16_098);
    advance_ticks(&mut world, 30);
    for _ in 0..10 {
        world.force_rolls([0; 64]);
        kill(&mut world, 20_120);
    }
    assert_eq!(hold(&world, 36_077), 10);
    assert_eq!(quest_cond(&world, PLAYER, CHAINS), Some(2));

    unsummon_agathion(&mut world, PLAYER);
    kill(&mut world, 20_120);
    assert_eq!(hold(&world, 36_077), 10, "the eater is gone");
}

/// Round 5: after the day's penance the Dark Judge has Java's no-quest page,
/// not the daily-reset notice.
#[test]
fn the_dark_judge_after_the_days_penance() {
    let (mut world, mut rx) = at_step(85, CHAINS, "2");
    let judge = npc_here(&mut world, 30_981);
    give_item(&mut world, PLAYER, 990_500, 36_077, 10);
    event(&mut world, judge, CHAINS, "30981-09.html");
    assert!(quest_completed(&world, PLAYER, CHAINS));
    drain(&mut rx);
    talk(&mut world, judge, CHAINS);
    let page = any_html(&mut rx);
    assert!(page.contains("not on a quest"), "{page}");
}

/// Round 5: 337's Gabrielle takes one Mark of Watchman for the Herald, as in
/// Java, not every mark held.
#[test]
fn gabrielle_takes_one_mark_for_the_herald() {
    const AUDIENCE: &str = "Q00337_AudienceWithTheLandDragon";
    const MARK: i32 = 3864;
    let (mut world, _rx) = at_step(85, AUDIENCE, "2");
    let gabrielle = npc_here(&mut world, 30_753);
    give_item(&mut world, PLAYER, 990_337, MARK, 2);
    talk(&mut world, gabrielle, AUDIENCE);
    assert_eq!(quest_cond(&world, PLAYER, AUDIENCE), Some(3));
    assert_eq!(hold(&world, MARK), 1);
    assert_eq!(hold(&world, 3890), 1, "the Herald of Slayer");
}

/// Round 6: 738's start button refuses a player with Tarti's ten reports,
/// as her talk does; with nine it starts.
#[test]
fn tarti_takes_no_one_with_the_ten_reports() {
    const QUEST: &str = "Q00738_DimensionalExplorationOfTheUnworldlyVisitors";
    const REPORT: i32 = 48_164;
    for (reports, starts) in [(9, true), (10, false)] {
        let (mut world, mut rx) = ti_world(95);
        complete(&mut world, "Q10571_StrategicReconciliation");
        give_item(&mut world, PLAYER, 990_738, REPORT, reports);
        let tarti = npc_here(&mut world, 34_360);
        drain(&mut rx);
        talk(&mut world, tarti, QUEST);
        let page = any_html(&mut rx);
        assert_eq!(page.contains("dimension investigation"), !starts, "{page}");
        event(&mut world, tarti, QUEST, "34360-04.htm");
        assert_eq!(
            quest_cond(&world, PLAYER, QUEST) == Some(1),
            starts,
            "{reports} reports"
        );
    }
}

/// Round 6: the Dark Rider counts for 760 in the killer's party within
/// `AltPartyRange` only (F202), not for a member far away.
#[test]
fn the_dark_rider_counts_for_the_party_in_range() {
    const QUEST: &str = "Q00760_BlockTheExit";
    const FAR: i32 = 7_960;
    let (mut world, _rx) = at_step(99, QUEST, "1");
    let _far_rx = ingame_player(&mut world, 2, FAR, SPOT.0 + 20_000, SPOT.1, SPOT.2);
    give_quest(&mut world, FAR, QUEST, "1");
    make_party(&mut world, &[PLAYER, FAR], LootRule::FindersKeepers);
    kill(&mut world, 26_102);
    assert_eq!(quest_cond(&world, PLAYER, QUEST), Some(2));
    assert_eq!(quest_cond(&world, FAR, QUEST), Some(1), "too far away");
}

/// Round 6: Krenaht pays 843 to a player who has since lost a level, as in
/// Java; the reward has no level check.
#[test]
fn krenaht_pays_a_player_below_the_quests_level() {
    const QUEST: &str = "Q00843_GiantEvolutionControl";
    let (mut world, _rx) = at_step(99, QUEST, "4");
    let krenaht = npc_here(&mut world, 34_237);
    world.force_rolls([0]);
    menu(&mut world, PLAYER, krenaht, 843, 3101);
    assert!(quest_completed(&world, PLAYER, QUEST));
    assert_eq!(hold(&world, 47_184), 1, "the basic supply box");
}

/// Round 6: alone, a 783 hunter is counted within `AltPartyRange` of the
/// kill, as Java's `getRandomPartyMemberState` measures, not within 1000.
#[test]
fn a_lone_vestige_hunter_is_counted_within_party_range() {
    const QUEST: &str = "Q00783_VestigeOfTheMagicPower";
    let (mut world, _rx) = at_step(99, QUEST, "2");
    let smaug =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 23_384, SPOT.0 + 1_200, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    game_loop::npc::death::npc_do_die(&mut world, smaug, PLAYER);
    assert_eq!(hold(&world, 46_557), 1, "a fragment at 1200");
}

/// 456: the corpses give to those of the channel who fought.
#[test]
fn the_corpses_give_their_essence_to_those_who_fought() {
    const QUEST: &str = "Q00456_DontKnowDontCare";
    let (mut world, _rx, _) = raid();
    let home = RAID.len() as u32 + 1;
    for extra in 0..4 {
        let oid = 7_950 + extra;
        let _rx = ingame_player(&mut world, home + extra as u32, oid, SPOT.0, SPOT.1, SPOT.2);
        let party = game_loop::party::command_channel::party_id_of(&world, RAID[7]).unwrap();
        world.parties.get_mut(&party).unwrap().members.push(oid);
        world.objects.add_components(&oid, PartyRef(party));
    }
    for member in [PLAYER, RAID[1]] {
        give_quest(&mut world, member, QUEST, "1");
    }
    for (place, boss) in [25_725, 25_726, 25_727].into_iter().enumerate() {
        let boss_here = npc_here(&mut world, boss);
        super::tauti_tests::strike(&mut world, boss_here, 0.5);
        game_loop::npc::death::npc_do_die(&mut world, boss_here, PLAYER);
        let body = 32_884 + place as i32;
        let corpse = super::beleth_tests::living(&world, body)[0];
        crate::game_loop::quests::notify_first_talk(&mut world, 1, PLAYER, corpse, body);
        crate::game_loop::quests::notify_first_talk(&mut world, 2, RAID[1], corpse, body);
    }
    assert_eq!(quest_cond(&world, PLAYER, QUEST), Some(2), "three essences");
    assert_eq!(
        quest_cond(&world, RAID[1], QUEST),
        Some(1),
        "they only watched"
    );
}

#[test]
fn a_line_on_the_world_channel_counts() {
    const QUEST: &str = "Q10815_StepUp";
    let (mut world, _rx) = at_step(99, QUEST, "1");
    world.cfg.general.world_chat_enabled = true;
    let mut w = PacketWriter::new();
    w.write_string("hello");
    w.write_i32(data::enums::ChatType::World as i32);
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &w.into_bytes());
    let quests = world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    assert_eq!(
        quests.0[QUEST].vars.get("chat").map(String::as_str),
        Some("1")
    );
}

#[test]
fn learned_abilities_are_the_last_of_the_first_test() {
    const QUEST: &str = "Q10811_ExaltedOneWhoFacesTheLimit";
    let (mut world, _rx) = at_step(99, QUEST, "2");
    for (i, item) in [45_623, 45_624, 45_625, 45_626].into_iter().enumerate() {
        give_item(&mut world, PLAYER, 91_000 + i as i32, item, 1);
    }
    crate::game_loop::skills::ability::set_ability_points_used(&mut world, PLAYER, 15);
    crate::game_loop::quests::notify_ability_points_changed(&mut world, PLAYER);
    assert_eq!(
        quest_cond(&world, PLAYER, QUEST),
        Some(2),
        "one point short"
    );
    crate::game_loop::skills::ability::set_ability_points_used(&mut world, PLAYER, 16);
    crate::game_loop::quests::notify_ability_points_changed(&mut world, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, QUEST), Some(3));
}

/// F237: a mark of valor to everyone still on the field, and no one else.
#[test]
fn a_sieges_end_gives_a_mark_of_valor_on_the_field() {
    const QUEST: &str = "Q10825_ForVictory";
    const GIRAN: i32 = 3;
    let field = (116_400, 145_600, -2_564);
    for (place, marks) in [(SPOT, 0), (field, 1)] {
        let (mut world, _rx) = at_step(100, QUEST, "1");
        world.castles = vec![castle_row(GIRAN, "Giran")];
        world.sieges.insert(GIRAN, siege_with_attacker(GIRAN));
        let on = world
            .data
            .zone_data
            .siege_castle_at(place.0, place.1, place.2);
        assert_eq!(on == Some(GIRAN), marks == 1);
        crate::game_loop::siege::start_siege(&mut world, GIRAN, 0);
        set_position(&mut world, PLAYER, place);
        crate::game_loop::siege::end_siege(&mut world, GIRAN);
        assert_eq!(hold(&world, 46_059), marks);
    }
}

/// The last of the four errands for the Blackbirds sets 10836 going, in
/// whatever order they are done.
#[test]
fn the_four_reports_reach_the_blackbird_clan() {
    const MAIN: &str = "Q10836_DisappearedClanMember";
    const LAST: &str = "Q10837_LookingForTheBlackbirdClanMember";
    let (mut world, _rx) = at_step(101, MAIN, "1");
    for (i, item) in [46_135, 46_136, 46_137].into_iter().enumerate() {
        give_item(&mut world, PLAYER, 91_000 + i as i32, item, 1);
    }
    let quests = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    let qs = quests.0.entry(LAST.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), "2".into());
    let glenkinchie = npc_here(&mut world, 34_063);
    talk(&mut world, glenkinchie, LAST);
    event(&mut world, glenkinchie, LAST, "34063-02.html");
    assert!(quest_completed(&world, PLAYER, LAST));
    assert_eq!(quest_cond(&world, PLAYER, MAIN), Some(2));
}
