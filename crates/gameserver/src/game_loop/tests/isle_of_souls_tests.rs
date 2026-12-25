//! The Isle of Souls and the Seal of Shilen: quests 493, 567–569, 587, 588,
//! 752, 753, 10386, 10387 and 10567.

use super::hunters_guild_tests::{MATE, mate_on};
use super::kartia_tests::done_today;
use super::level_74_to_79_tests::kill_until;
use super::level_80_tests::new_day;
use super::penny_missions_tests::{ADEN_SCROLL, PENNY, guild_points, page};
use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::*;
use data::model::components::social::Quests;
use data::model::components::stats::Vitals;

const HESED: i32 = 33780;
const VERNA: i32 = 33796;
const TAPOY: i32 = 30499;
const WATCHMAN: i32 = 33797;
const GEORGIO: i32 = 33515;
const Q493: &str = "Q00493_KickingOutUnwelcomeGuests";
const Q567: &str = "Q00567_BasicMissionIsleOfSouls";
const Q568: &str = "Q00568_SpecialMissionNornilsCave";
const Q569: &str = "Q00569_BasicMissionSealOfShilen";
const Q587: &str = "Q00587_MoreAggressiveOperation";
const Q588: &str = "Q00588_HeadOnCrash";
const Q752: &str = "Q00752_UncoverTheSecret";
const Q753: &str = "Q00753_ReactingToACrisis";
const Q10386: &str = "Q10386_MysteriousJourney";
const Q10387: &str = "Q10387_SoullessOne";
const Q10567: &str = "Q10567_SpecialMissionNornilsGarden";

fn exp(world: &World) -> i64 {
    let player = world.objects.get_component::<model::Player>(&PLAYER);
    player.unwrap().exp
}

fn set_var(world: &mut World, quest: &str, key: &str, value: &str) {
    let quests = world.objects.get_component_mut::<Quests>(&PLAYER).unwrap();
    let qs = quests.0.get_mut(quest).unwrap();
    qs.vars.insert(key.into(), value.into());
}

/// A kill where every roll comes out as `roll`.
pub(super) fn kill_rolling(world: &mut World, npc_id: i32, roll: i32) {
    let mob = npc_here(world, npc_id);
    world.force_rolls([roll; 200]);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
    world.clear_forced_rolls();
}

/// 10386: one Vaccine Box however often the button is pressed, and each step
/// in its turn. 10387 wants it done, the party kills Spicula Zero, and the
/// third reward is the page's four pouches (F215).
#[test]
fn q10386_and_q10387() {
    let (mut world, mut rx) = ti_world(92);
    let [tapoy, hesed, watchman, verna] =
        [TAPOY, HESED, WATCHMAN, VERNA].map(|n| npc_here(&mut world, n));
    talk(&mut world, tapoy, Q10386);
    event(&mut world, tapoy, Q10386, "30499-03.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10386), Some(1), "level 93");
    set_level(&mut world, PLAYER, 93);
    talk(&mut world, tapoy, Q10386);
    event(&mut world, tapoy, Q10386, "30499-03.htm");
    event(&mut world, tapoy, Q10386, "30499-03.htm");
    assert_eq!(item_count(&world, PLAYER, 36073), 1);
    event(&mut world, verna, Q10386, "33796-03.html");
    event(&mut world, watchman, Q10386, "33797-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10386), Some(1));
    event(&mut world, hesed, Q10386, "33780-04.html");
    event(&mut world, watchman, Q10386, "33797-03.html");
    assert_eq!(item_count(&world, PLAYER, 36073), 0);
    talk(&mut world, hesed, Q10386);
    assert_eq!(quest_cond(&world, PLAYER, Q10386), Some(3));
    event(&mut world, verna, Q10386, "33796-03.html");
    talk(&mut world, hesed, Q10387);
    event(&mut world, hesed, Q10387, "33780-02.htm");
    assert_ne!(
        quest_cond(&world, PLAYER, Q10387),
        Some(1),
        "the journey first"
    );
    talk(&mut world, hesed, Q10386);
    assert!(quest_completed(&world, PLAYER, Q10386));
    assert_eq!(item_count(&world, PLAYER, 17526), 1);

    set_level(&mut world, PLAYER, 93);
    talk(&mut world, hesed, Q10387);
    event(&mut world, hesed, Q10387, "33780-02.htm");
    mate_on(&mut world, Q10387, 2, 100);
    kill(&mut world, 25901);
    assert_eq!(quest_cond(&world, PLAYER, Q10387), Some(1));
    assert_eq!(quest_cond(&world, MATE, Q10387), Some(3));
    event(&mut world, verna, Q10387, "33796-05.html");
    event(&mut world, verna, Q10387, "reward3");
    kill(&mut world, 25901);
    assert_eq!(quest_cond(&world, PLAYER, Q10387), Some(3));
    assert!(page(&mut world, &mut rx, verna, Q10387).contains("33796-08.html"));
    event(&mut world, verna, Q10387, "reward3");
    assert!(quest_completed(&world, PLAYER, Q10387));
    assert_eq!(item_count(&world, PLAYER, 34861), 4);
    assert_eq!(item_count(&world, PLAYER, 17527), 5);
}

/// 587: 400 around the tents and four modules, which only a berserk golem
/// has, and only a control golem goes berserk.
#[test]
fn q587_more_aggressive_operation() {
    let (mut world, _rx) = ti_world(93);
    let hesed = npc_here(&mut world, HESED);
    talk(&mut world, hesed, Q587);
    event(&mut world, hesed, Q587, "33780-04.htm");
    event(&mut world, hesed, Q587, "33780-08.html");
    kill_rolling(&mut world, 23261, 50);
    assert_eq!(npc_count(&mut world, 24130), 0);
    kill_rolling(&mut world, 23261, 49);
    let golem = npcs_of(&mut world, 24130)[0];
    let hate = world.objects.get_component::<model::npc::AggroList>(&golem);
    assert!(hate.unwrap().0.contains_key(&PLAYER));
    kill_rolling(&mut world, 24130, 40);
    assert_eq!(item_count(&world, PLAYER, 48383), 0);
    for _ in 0..40 {
        kill(&mut world, 24130);
    }
    assert_eq!(item_count(&world, PLAYER, 48383), 4);
    set_var(&mut world, Q587, "killed_23254", "398");
    kill(&mut world, 23254);
    assert_eq!(quest_cond(&world, PLAYER, Q587), Some(1));
    kill(&mut world, 23267);
    assert_eq!(quest_cond(&world, PLAYER, Q587), Some(2));
    event(&mut world, hesed, Q587, "33780-08.html");
    assert!(quest_completed(&world, PLAYER, Q587));
    assert_eq!(item_count(&world, PLAYER, 48383), 0);
}

/// 588: five larvae, no pay before (F215), and one click the next day.
#[test]
fn q588_head_on_crash() {
    let (mut world, mut rx) = ti_world(93);
    let verna = npc_here(&mut world, VERNA);
    talk(&mut world, verna, Q588);
    event(&mut world, verna, Q588, "33796-02.htm");
    for _ in 0..4 {
        kill(&mut world, 23304);
    }
    event(&mut world, verna, Q588, "33796-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q588), Some(1));
    kill(&mut world, 23304);
    assert_eq!(quest_cond(&world, PLAYER, Q588), Some(2));
    event(&mut world, verna, Q588, "33796-05.html");
    assert!(quest_completed(&world, PLAYER, Q588));
    set_level(&mut world, PLAYER, 93);
    new_day(&mut world, Q588);
    assert!(page(&mut world, &mut rx, verna, Q588).contains("33796-02.htm"));
    // Too high by the next day.
    set_level(&mut world, PLAYER, 104);
    complete(&mut world, Q588);
    new_day(&mut world, Q588);
    assert!(!page(&mut world, &mut rx, verna, Q588).contains("33796-02.htm"));
}

/// 752: ten traces from the Yin kind, twenty from the rest.
#[test]
fn q752_uncover_the_secret() {
    let (mut world, mut rx) = ti_world(93);
    let hesed = npc_here(&mut world, HESED);
    assert!(page(&mut world, &mut rx, hesed, Q752).contains("Mystrerious Journey"));
    complete(&mut world, Q10386);
    talk(&mut world, hesed, Q752);
    event(&mut world, hesed, Q752, "33780-04.htm");
    event(&mut world, hesed, Q752, "33780-05.html");
    kill_rolling(&mut world, 23254, 5);
    kill_rolling(&mut world, 23254, 4);
    assert_eq!(item_count(&world, PLAYER, 36074), 1);
    kill_rolling(&mut world, 23246, 10);
    kill_rolling(&mut world, 23246, 9);
    assert_eq!(item_count(&world, PLAYER, 36075), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q752), Some(1));
    give_item(&mut world, PLAYER, 990_001, 36075, 19);
    give_item(&mut world, PLAYER, 990_002, 36074, 8);
    kill(&mut world, 23246);
    assert_eq!(item_count(&world, PLAYER, 36075), 20);
    assert_eq!(quest_cond(&world, PLAYER, Q752), Some(1));
    kill_until(&mut world, Q752, 23303, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q752), Some(2));
    event(&mut world, hesed, Q752, "33780-05.html");
    assert!(quest_completed(&world, PLAYER, Q752));
    assert_eq!(item_count(&world, PLAYER, 36082), 1);
}

/// 753: the generators come with the officers, the vaccine takes half their
/// HP, and four golems avenge each. F215: it ends once.
#[test]
fn q753_reacting_to_a_crisis() {
    let (mut world, _rx) = ti_world(93);
    let verna = npc_here(&mut world, VERNA);
    complete(&mut world, Q10386);
    kill_rolling(&mut world, 23275, 10);
    assert_eq!(npc_count(&mut world, 19296), 0);
    // Without the quest too.
    kill_rolling(&mut world, 23275, 9);
    let generator = npcs_of(&mut world, 19296)[0];
    talk(&mut world, verna, Q753);
    event(&mut world, verna, Q753, "33796-02.htm");
    event(&mut world, verna, Q753, "33796-02.htm");
    event(&mut world, verna, Q753, "33796-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q753), Some(1));
    assert_eq!(item_count(&world, PLAYER, 36065), 1);

    let hp = |world: &World| game_loop::helpers::hp_fraction(world, generator).unwrap();
    // Java asks for the caster's target, not the skill's.
    let vaccinate = |world: &mut World, target: i32| {
        game_loop::combat::target::set_target(world, 1, PLAYER, Some(target));
        game_loop::quests::notify_skill_see(
            world,
            PLAYER,
            generator,
            19296,
            9584,
            1,
            &[target],
            false,
        );
    };
    vaccinate(&mut world, verna);
    assert!(hp(&world) > 0.99);
    vaccinate(&mut world, generator);
    assert!((hp(&world) - 0.5).abs() < 0.01, "{}", hp(&world));
    vaccinate(&mut world, generator);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&generator)
            .is_none_or(|v| v.dead)
    );
    let golems = npcs_of(&mut world, 23269);
    assert_eq!(golems.len(), 4);
    let hate = world
        .objects
        .get_component::<model::npc::AggroList>(&golems[0]);
    assert!(hate.unwrap().0.contains_key(&PLAYER));

    for _ in 0..4 {
        kill(&mut world, 19296);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q753), Some(1), "and the keys");
    give_item(&mut world, PLAYER, 990_003, 36054, 29);
    kill_until(&mut world, Q753, 23270, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q753), Some(2));
    assert_eq!(item_count(&world, PLAYER, 36054), 30);
    assert_eq!(item_count(&world, PLAYER, 36065), 0);
    event(&mut world, verna, Q753, "33796-05.html");
    assert!(quest_completed(&world, PLAYER, Q753));
}

/// 753 the other way round: the last generator ends it when the keys are in.
#[test]
fn q753_keys_first() {
    let (mut world, _rx) = ti_world(93);
    let verna = npc_here(&mut world, VERNA);
    complete(&mut world, Q10386);
    talk(&mut world, verna, Q753);
    event(&mut world, verna, Q753, "33796-02.htm");
    give_item(&mut world, PLAYER, 990_004, 36054, 30);
    for _ in 0..4 {
        kill(&mut world, 19296);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q753), Some(1));
    kill(&mut world, 19296);
    assert_eq!(quest_cond(&world, PLAYER, Q753), Some(2));
}

/// 567: the whole way, one scroll home, today's dailies.
#[test]
fn q567_basic_mission_isle_of_souls() {
    let (mut world, mut rx) = ti_world(93);
    let [penny, tapoy, hesed] = [PENNY, TAPOY, HESED].map(|n| npc_here(&mut world, n));
    assert!(page(&mut world, &mut rx, penny, Q567).contains("faction level 5"));
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", 40000);
    let points = guild_points(&world);
    talk(&mut world, penny, Q567);
    event(&mut world, penny, Q567, "34413-04.htm");
    for button in [
        "34413-10.html",
        "30499-03.html",
        "33780-03.html",
        "33780-05.html",
    ] {
        event(&mut world, penny, Q567, button);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q567), Some(1));
    // F215: the button that takes the mission.
    drain(&mut rx);
    event(&mut world, penny, Q567, "34413-05.html");
    assert!(any_html(&mut rx).contains("34413-06.html"));
    event(&mut world, penny, Q567, "34413-08.html");
    talk(&mut world, tapoy, Q567);
    event(&mut world, tapoy, Q567, "30499-03.html");
    talk(&mut world, tapoy, Q567);
    assert_eq!(
        quest_cond(&world, PLAYER, Q567),
        Some(3),
        "the journey first"
    );
    assert!(page(&mut world, &mut rx, penny, Q567).contains("Lapathia"));
    complete(&mut world, Q10386);
    assert!(page(&mut world, &mut rx, tapoy, Q567).contains("Teleport Device"));
    assert_eq!(quest_cond(&world, PLAYER, Q567), Some(4));
    talk(&mut world, hesed, Q567);
    event(&mut world, hesed, Q567, "33780-03.html");
    done_today(&mut world, Q752);
    complete(&mut world, Q587);
    new_day(&mut world, Q587);
    talk(&mut world, hesed, Q567);
    assert_eq!(quest_cond(&world, PLAYER, Q567), Some(5), "yesterday's");
    done_today(&mut world, Q587);
    talk(&mut world, hesed, Q567);
    assert_eq!(quest_cond(&world, PLAYER, Q567), Some(6));
    give_item(&mut world, PLAYER, 990_005, ADEN_SCROLL, 2);
    event(&mut world, hesed, Q567, "usescroll");
    assert_eq!(
        item_count(&world, PLAYER, ADEN_SCROLL),
        2,
        "the player's own"
    );
    event(&mut world, hesed, Q567, "33780-05.html");
    event(&mut world, hesed, Q567, "33780-05.html");
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 3);
    event(&mut world, hesed, Q567, "usescroll");
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 2);
    let at = world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((at.x, at.y), (146632, 26760));
    let penny =
        game_loop::npc::spawn::spawn_npc_at(&mut world, PENNY, 146632, 26760, -2213, 0).unwrap();
    assert!(page(&mut world, &mut rx, penny, Q567).contains("34413-10.html"));
    event(&mut world, penny, Q567, "34413-10.html");
    assert!(quest_completed(&world, PLAYER, Q567));
    assert_eq!(guild_points(&world), points + 260);
    assert_eq!(item_count(&world, PLAYER, 47059), 1);
    set_level(&mut world, PLAYER, 94);
    new_day(&mut world, Q567);
    assert!(page(&mut world, &mut rx, penny, Q567).contains("34413-02.htm"));
}

/// 568 wants 753 and 588, and takes level 95.
#[test]
fn q568_special_mission_nornils_cave() {
    let (mut world, _rx) = ti_world(95);
    let [penny, hesed] = [PENNY, HESED].map(|n| npc_here(&mut world, n));
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", 40000);
    talk(&mut world, penny, Q567);
    event(&mut world, penny, Q567, "34413-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q567), Some(1), "93 and 94");
    talk(&mut world, penny, Q568);
    event(&mut world, penny, Q568, "34413-04.htm");
    set_var(&mut world, Q568, "cond", "5");
    for quest in [Q752, Q587, Q753] {
        done_today(&mut world, quest);
    }
    talk(&mut world, hesed, Q568);
    assert_eq!(quest_cond(&world, PLAYER, Q568), Some(5));
    done_today(&mut world, Q588);
    talk(&mut world, hesed, Q568);
    event(&mut world, penny, Q568, "34413-10.html");
    assert!(quest_completed(&world, PLAYER, Q568));
    assert_eq!(item_count(&world, PLAYER, 39503), 1);
}

/// 10567: the same way, but once, and Soulless One done whenever.
#[test]
fn q10567_special_mission_nornils_garden() {
    let (mut world, mut rx) = ti_world(96);
    let [penny, tapoy, hesed] = [PENNY, TAPOY, HESED].map(|n| npc_here(&mut world, n));
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", 40000);
    let points = guild_points(&world);
    talk(&mut world, penny, Q10567);
    event(&mut world, penny, Q10567, "34413-04.htm");
    event(&mut world, penny, Q10567, "34413-10.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10567), Some(1));
    drain(&mut rx);
    event(&mut world, penny, Q10567, "34413-05.html");
    assert!(any_html(&mut rx).contains("34413-06.html"));
    event(&mut world, penny, Q10567, "34413-08.html");
    event(&mut world, tapoy, Q10567, "30499-03.html");
    complete(&mut world, Q10386);
    assert!(page(&mut world, &mut rx, tapoy, Q10567).contains("Soulless One"));
    event(&mut world, hesed, Q10567, "33780-03.html");
    talk(&mut world, hesed, Q10567);
    assert_eq!(quest_cond(&world, PLAYER, Q10567), Some(5));
    complete(&mut world, Q10387);
    new_day(&mut world, Q10387);
    assert!(page(&mut world, &mut rx, hesed, Q10567).contains("33780-05.html"));
    event(&mut world, hesed, Q10567, "33780-05.html");
    event(&mut world, hesed, Q10567, "33780-05.html");
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 1);
    event(&mut world, penny, Q10567, "34413-10.html");
    assert!(quest_completed(&world, PLAYER, Q10567));
    assert_eq!(guild_points(&world), points + 130);
    assert_eq!(item_count(&world, PLAYER, 39503), 1);
    set_level(&mut world, PLAYER, 96);
    new_day(&mut world, Q10567);
    assert!(!page(&mut world, &mut rx, penny, Q10567).contains("34413-02.htm"));
}

/// 493: fifty of each, for the party too. 569 sends the player there.
#[test]
fn q493_and_q569_seal_of_shilen() {
    let (mut world, mut rx) = ti_world(94);
    let [penny, georgio] = [PENNY, GEORGIO].map(|n| npc_here(&mut world, n));
    talk(&mut world, georgio, Q493);
    event(&mut world, georgio, Q493, "33515-05.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q493), Some(1), "level 95");
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", 40000);
    talk(&mut world, penny, Q569);
    event(&mut world, penny, Q569, "34413-04.htm");
    event(&mut world, penny, Q569, "34413-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q569), Some(1));
    event(&mut world, georgio, Q569, "33515-03.html");

    set_level(&mut world, PLAYER, 95);
    talk(&mut world, georgio, Q493);
    event(&mut world, georgio, Q493, "33515-05.htm");
    mate_on(&mut world, Q493, 1, 100);
    for guest in 23147..=23151 {
        assert_eq!(quest_cond(&world, PLAYER, Q493), Some(1));
        for _ in 0..50 {
            kill(&mut world, guest);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q493), Some(2));
    assert_eq!(quest_cond(&world, MATE, Q493), Some(2));
    complete(&mut world, Q493);
    new_day(&mut world, Q493);
    talk(&mut world, georgio, Q569);
    assert_eq!(quest_cond(&world, PLAYER, Q569), Some(2), "yesterday's");
    let before = exp(&world);
    set_var(&mut world, Q493, "cond", "2");
    let quests = world.objects.get_component_mut::<Quests>(&PLAYER).unwrap();
    quests.0.get_mut(Q493).unwrap().state = model::quest::state::STARTED;
    event(&mut world, georgio, Q493, "33515-08.html");
    assert!(quest_completed(&world, PLAYER, Q493));
    assert!(exp(&world) > before);

    assert!(page(&mut world, &mut rx, georgio, Q569).contains("Teleport Device"));
    assert_eq!(quest_cond(&world, PLAYER, Q569), Some(3));
    event(&mut world, georgio, Q569, "33515-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q569), Some(3));
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 1);
    event(&mut world, penny, Q569, "34413-07.html");
    assert!(quest_completed(&world, PLAYER, Q569));
    assert_eq!(guild_points(&world), 40130);
    assert_eq!(item_count(&world, PLAYER, 39504), 1);
    // F215: Georgio has nothing of it to offer.
    set_level(&mut world, PLAYER, 95);
    new_day(&mut world, Q569);
    assert!(!page(&mut world, &mut rx, georgio, Q569).contains("34413-02.htm"));
    assert!(page(&mut world, &mut rx, penny, Q569).contains("34413-02.htm"));
}

/// Verna's Vaccine used from the bag on a Golem Generator.
#[test]
fn the_vaccine_in_use() {
    let (mut world, _rx) = ti_world(93);
    let generator = npc_here(&mut world, 19296);
    give_item(&mut world, PLAYER, 990_009, 36065, 1);
    world
        .objects
        .add_components(&PLAYER, TargetRef(Some(generator)));
    items::handle_use_item(&mut world, 1, &use_item_body(990_009));
    advance_world(&mut world, 15);
    let left = game_loop::helpers::hp_fraction(&world, generator).unwrap();
    assert!((left - 0.5).abs() < 0.02, "{left}");
    assert_eq!(item_count(&world, PLAYER, 36065), 1, "kept");
}

/// What the quest window counts, the modules 587 wants beside the kills, the
/// third of 752's Yin kind, and 493's credit to a party member far away.
#[test]
fn counts_and_ranges() {
    let (mut world, _rx) = ti_world(95);
    let mut start = |quest: &str| {
        let mut quests = world
            .objects
            .get_component::<Quests>(&PLAYER)
            .cloned()
            .unwrap_or_default();
        let qs = quests.0.entry(quest.to_string()).or_default();
        qs.state = model::quest::state::STARTED;
        qs.vars.insert("cond".into(), "1".into());
        world.objects.add_components(&PLAYER, quests);
    };
    for quest in [Q493, Q587, Q588, Q752, Q753] {
        start(quest);
    }
    let log = |world: &mut World, quest: &str| {
        let script = world.quests.by_name(quest).unwrap().clone();
        let mut ctx = game_loop::quests::QuestCtx::outside_event(world, 1, PLAYER, script.clone());
        script.npc_log_list(&mut ctx)
    };
    kill(&mut world, 23304);
    assert_eq!(log(&mut world, Q588), [(58811, true, 1)]);
    kill(&mut world, 19296);
    assert_eq!(log(&mut world, Q753), [(539354, true, 1)]);
    set_var(&mut world, Q587, "killed_23254", "399");
    kill_rolling(&mut world, 23260, 99);
    assert_eq!(log(&mut world, Q587), [(58711, true, 400)]);
    assert_eq!(quest_cond(&world, PLAYER, Q587), Some(1), "no modules yet");
    kill_rolling(&mut world, 23262, 4);
    assert_eq!(item_count(&world, PLAYER, 36074), 1);

    mate_on(&mut world, Q493, 1, 5000);
    kill(&mut world, 23147);
    assert_eq!(log(&mut world, Q493)[0], (23147, false, 1));
    let quests = world.objects.get_component::<Quests>(&MATE).unwrap();
    assert_eq!(
        quests.0[Q493].vars.get("23147").map(String::as_str),
        Some("1"),
        "Java's actionForEachPlayer has no range"
    );
}
