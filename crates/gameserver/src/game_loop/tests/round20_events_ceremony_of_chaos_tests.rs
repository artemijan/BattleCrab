//! Round 20: the seasonal events, Saving Santa, birthdays, the Ceremony of
//! Chaos and TvT.
//! No test reads the wall clock: the event dates and the reuse waits run on
//! `world.forced_now_millis`.

use super::arena_event_tests::{ceremony, join};
use super::seasonal_event_tests::{begin, beside, give, press, setup};
use super::tvt_tests::{adena_count, fighting_arena, started_with_players};
use super::*;
use crate::game_loop::character::inventory::count_of;
use crate::game_loop::combat::death::player_do_die;
use crate::game_loop::events::long_time_event as lte;
use crate::game_loop::events::{ceremony_of_chaos, tvt};
use crate::game_loop::scheduler::ScheduledTask;
use data::model::components::combat::Immobilized;
use data::model::components::player::LastFolkNpc;
use data::model::components::social::PartyRef;
use data::model::event::{CeremonyPhase, CeremonyStep, TvtPhase};
use network::server_packets::sm_ids;

const ME: i32 = 8421;
const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
/// Noon of 24 December 2026, UTC.
const NOON: i64 = 20_811 * DAY + 12 * HOUR;

// --- the seasonal frame and its events -------------------------------------

/// Java answers only the pages of its `case "….htm"` list; Halloween has no
/// `onEvent` at all.
#[test]
fn a_page_off_the_scripts_list_answers_nothing() {
    let (mut world, _db, mut rx) = setup();
    for event in ["RedLibra", "BirthOfDraco", "Halloween", "GiftOfVitality"] {
        begin(&mut world, event);
    }
    beside(&mut world, 34211);
    let (html, _) = press(&mut world, &mut rx, "RedLibra", "34211-2.htm");
    assert!(!html.is_empty(), "a listed page opens");
    beside(&mut world, 33687);
    let (html, _) = press(&mut world, &mut rx, "BirthOfDraco", "33687-02.htm");
    assert!(
        html.is_empty(),
        "the agathion page is not on the list: {html}"
    );
    beside(&mut world, 13135);
    let (html, _) = press(&mut world, &mut rx, "Halloween", "13135-01.htm");
    assert!(html.is_empty(), "Halloween answers no button: {html}");
    // A script that echoes its event still does.
    beside(&mut world, 4306);
    let (html, _) = press(&mut world, &mut rx, "GiftOfVitality", "4306-02.htm");
    assert!(!html.is_empty());
}

/// `getRandom(100) > 50` loses: a roll of 50 wins.
#[test]
fn heavy_medal_wins_on_fifty() {
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "HeavyMedal");
    beside(&mut world, 31229);
    give(&mut world, 6393, 5);
    world.force_roll(50);
    let (html, _) = press(&mut world, &mut rx, "HeavyMedal", "heads");
    assert_eq!(count_of(&world, ME, 6399), 1, "{html}");
}

/// Freya's potion waits twenty hours on the game's clock.
#[test]
fn freyas_potion_waits_on_the_games_clock() {
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "FreyaCelebration");
    beside(&mut world, 13296);
    give(&mut world, 57, 3);
    world.forced_now_millis = Some(NOON);
    press(&mut world, &mut rx, "FreyaCelebration", "give_potion");
    assert_eq!(count_of(&world, ME, 15440), 1);
    world.forced_now_millis = Some(NOON + 20 * HOUR - 60_000);
    let (_, out) = press(&mut world, &mut rx, "FreyaCelebration", "give_potion");
    assert!(has_sm(
        &out,
        sm_ids::S1_WILL_BE_AVAILABLE_FOR_RE_USE_AFTER_S2_HR_S3_MIN
    ));
    assert_eq!(count_of(&world, ME, 15440), 1);
    world.forced_now_millis = Some(NOON + 20 * HOUR + 1);
    press(&mut world, &mut rx, "FreyaCelebration", "give_potion");
    assert_eq!(count_of(&world, ME, 15440), 2);
}

fn date(at: i64) -> String {
    let (y, m, d, ..) = commons::util::civil_from_millis(at);
    format!("{d:02} {m:02} {y:04}")
}

/// `doEventDrop(lastAttacker, this)`: the event's item goes to the killing
/// blow, the monster's own drops to the top damage dealer.
#[test]
fn the_event_drop_goes_to_the_killing_blow() {
    const OTHER: i32 = 8422;
    const EVENT_ITEM: i32 = 34863;
    let (mut world, _db, _rx) = setup();
    world.forced_now_millis = Some(NOON);
    let xml = format!(
        r#"<event name="Test" active="{}-{}">
        <droplist><add item="{EVENT_ITEM}" min="2" max="2" chance="100%" /></droplist></event>"#,
        date(NOON - DAY),
        date(NOON + 5 * DAY),
    );
    let ev = lte::parse_config("BirthOfDraco", &xml, NOON, &|_| true, &|_| true);
    lte::init_one(&mut world, ev, NOON);
    world.cfg.character.auto_loot = true;
    let (x, y, z) = game_loop::space::position::pos_of(&world, ME).unwrap();
    let _other_rx = ingame_player(&mut world, 2, OTHER, x + 20, y, z);
    let level = world.data.npc_data.get(20_001).unwrap().level;
    for oid in [ME, OTHER] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .level = level;
    }
    let wolf = beside(&mut world, 20_001);
    let hp = world
        .objects
        .get_component::<model::components::stats::Vitals>(&wolf)
        .unwrap()
        .cur_hp;
    game_loop::combat::npc_receive_damage(&mut world, wolf, ME, hp - 1.0, Default::default());
    game_loop::combat::npc_receive_damage(&mut world, wolf, OTHER, 5.0, Default::default());
    assert_eq!(count_of(&world, OTHER, EVENT_ITEM), 2, "the killer's");
    assert_eq!(count_of(&world, ME, EVENT_ITEM), 0);
}

/// `addSpawn(…, isSummonSpawn = true)`: Alegria appears as one summoned.
#[test]
fn alegria_appears_as_one_summoned() {
    let (mut world, _db, _rx) = setup();
    let gatekeeper = beside(&mut world, 30080);
    world.objects.add_components(&ME, LastFolkNpc(gatekeeper));
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script CharacterBirthday"));
    let alegria = world.npcs_with_id(32600).to_vec();
    assert_eq!(alegria.len(), 1);
    assert!(
        world
            .objects
            .get_component::<data::model::npc::Npc>(&alegria[0])
            .unwrap()
            .show_summon_animation
    );
}

// --- the Ceremony of Chaos --------------------------------------------------

/// The match starts with its "1 second" line, and runs to the end of the
/// arena's time, a second short.
#[test]
fn the_ceremony_fights_on_the_arenas_clock() {
    let (mut world, _, _who, _rx) = ceremony(2);
    join(&mut world, 2);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    advance_ticks(&mut world, 601);
    advance_ticks(&mut world, 595);
    let m = world.events.ceremony.matches[0].clone();
    assert_eq!(m.phase, CeremonyPhase::Fighting);
    let end = world.instances.get(m.instance).unwrap().end_tick.unwrap();
    assert_eq!(m.ends_at_tick, end - 10);
}

/// A tie pays no best killer.
#[test]
fn a_tied_ceremony_pays_no_best_killer() {
    const BEST_KILLER_REWARD: i32 = 35982;
    let (mut world, _, who, mut rx) = ceremony(4);
    join(&mut world, 4);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    advance_ticks(&mut world, 601 + 602);
    player_do_die(&mut world, who[2], who[0]);
    player_do_die(&mut world, who[3], who[1]);
    drain(&mut rx[0]);
    advance_ticks(&mut world, 5410);
    assert!(has_sm(
        &drain(&mut rx[0]),
        sm_ids::THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE
    ));
    for &oid in &who {
        assert_eq!(item_count(&world, oid, BEST_KILLER_REWARD), 0);
    }
}

// --- TvT ----------------------------------------------------------------------

/// Salvation's floor is level 85.
#[test]
fn tvt_takes_level_85() {
    let (mut world, _) = started_with_players(0);
    for (oid, level, page) in [
        (300, 84, "registration-failed.html"),
        (301, 85, "registration-success.html"),
    ] {
        ingame_player(&mut world, oid as u32, oid, 83425, 148585, -3406);
        set_level(&mut world, oid, level);
        let html = tvt::on_manager_event(&mut world, oid as u32, oid, "Participate");
        assert_eq!(html.as_deref(), Some(page), "at {level}");
    }
}

/// J, fixed: no signing up once the arena stands.
#[test]
fn tvt_takes_no_registration_after_the_teleport() {
    let (mut world, _) = fighting_arena(4);
    ingame_player(&mut world, 9, 300, 83425, 148585, -3406);
    set_level(&mut world, 300, 90);
    assert_eq!(
        tvt::on_manager_event(&mut world, 9, 300, "Participate"),
        None
    );
    assert!(!world.events.tvt.player_list.contains(&300));
}

/// A forfeit goes to the team left, whatever the score.
#[test]
fn a_tvt_forfeit_goes_to_the_team_left() {
    let (mut world, _) = fighting_arena(4);
    insert_adena_template(&mut world);
    world.events.tvt.blue_score = 3;
    for blue in world.events.tvt.blue_team.clone() {
        tvt::on_player_logout(&mut world, blue);
    }
    assert!(world.events.tvt.team_forfeit);
    tvt::end_fight(&mut world);
    for red in world.events.tvt.red_team.clone() {
        assert_eq!(adena_count(&world, red), 1_000_000);
    }
}

/// The registration's last minutes are announced, and a stopped event's
/// warnings do not reach the next one.
#[test]
fn tvt_announces_the_registrations_last_minutes() {
    let (mut world, _) = started_with_players(0);
    let warnings = |world: &World| {
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .filter_map(|t| match t {
                ScheduledTask::TvtRegistrationWarn { minutes, seq } => Some((*minutes, *seq)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let armed = warnings(&world);
    let mut minutes: Vec<i32> = armed.iter().map(|w| w.0).collect();
    minutes.sort_unstable();
    assert_eq!(minutes, [1, 2, 3, 4, 5]);
    let mut rx = ingame_player(&mut world, 9, 300, 0, 0, 0);
    drain(&mut rx);
    tvt::registration_warn(&mut world, 5, armed[0].1);
    assert!(
        !drain(&mut rx).is_empty(),
        "the live event's warning is said"
    );
    let stale = armed[0].1;
    tvt::event_stop(&mut world);
    tvt::event_start(&mut world);
    drain(&mut rx);
    tvt::registration_warn(&mut world, 5, stale);
    assert!(drain(&mut rx).is_empty(), "the old event's is not");
}

/// The event's parties break up at the end, and a stop thaws whoever the end
/// froze.
#[test]
fn tvt_ends_with_no_party_and_nobody_frozen() {
    let (mut world, oids) = fighting_arena(4);
    assert!(world.objects.has_component::<PartyRef>(&oids[0]));
    tvt::end_fight(&mut world);
    assert!(world.objects.has_component::<Immobilized>(&oids[0]));
    tvt::teleport_out(&mut world);
    for &oid in &oids {
        assert!(!world.objects.has_component::<PartyRef>(&oid));
    }

    let (mut world, oids) = fighting_arena(4);
    tvt::end_fight(&mut world);
    assert_eq!(world.events.tvt.phase, TvtPhase::Ending);
    tvt::event_stop(&mut world);
    for &oid in &oids {
        assert!(!world.objects.has_component::<Immobilized>(&oid));
    }
}

/// A fighting participant asks for the buffs: `manager-combat.html`.
#[test]
fn the_tvt_buffer_refuses_a_fighter_with_its_page() {
    use data::model::components::combat::AttackState;
    let (mut world, _) = fighting_arena(4);
    let player = world.events.tvt.blue_team[0];
    let manager = world.events.tvt.arena_managers[0];
    world.objects.add_components(&player, LastFolkNpc(manager));
    world.objects.add_components(
        &player,
        AttackState {
            attack_end_tick: 0,
            stance_until_tick: world.tick + 100,
            swing_seq: 0,
            finish_cancelled: false,
            auto_attacking: true,
        },
    );
    assert_eq!(
        tvt::on_manager_event(&mut world, 1, player, "BuffHeal").as_deref(),
        Some("manager-combat.html")
    );
}
