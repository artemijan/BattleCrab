//! Levels 74–79: the Antique Brooch's lullaby (119), Fundin's parcel (13),
//! Lekon's flying lessons (10273, 10274), and the Adventurer's dailies for
//! Dolphren and Bestian (488, 489); the Olympiad dailies (551, 553); and
//! the war on Varka and Ketra, Kekropus' (10419–10422, 10424–10427) and
//! Navari's (10521–10528); Gerkenshtein's succubi (10370–10372) and Sirik's
//! daily (491); the Judicator transfer (61), the Varka and Ketra dailies
//! (764, 765) and Rooney's lavasauruses (901).

use super::forsaken_plains_tests::stand_at;
use super::swamp_and_forest_tests::letter;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q13: &str = "Q00013_ParcelDelivery";
const Q119: &str = "Q00119_LastImperialPrince";
const Q488: &str = "Q00488_WondersOfCaring";
const Q489: &str = "Q00489_InThisQuietPlace";
const Q10273: &str = "Q10273_GoodDayToFly";
const Q10274: &str = "Q10274_CollectingInTheAir";
const ADVENTURER: i32 = 32327;
const LEKON: i32 = 32557;

/// 13: one package, delivered once. F176: a second press of the start
/// button gives no second package.
#[test]
fn q13_parcel_delivery() {
    let (mut world, _rx) = ti_world(74);
    let fundin = npc_here(&mut world, 31274);
    let vulcan = npc_here(&mut world, 31539);
    talk(&mut world, fundin, Q13);
    event(&mut world, fundin, Q13, "31274-02.html");
    event(&mut world, fundin, Q13, "31274-02.html");
    assert_eq!(item_count(&world, PLAYER, 7263), 1);
    event(&mut world, vulcan, Q13, "31539-01.html");
    assert!(quest_completed(&world, PLAYER, Q13));
}

/// 119, F197: coming back without the brooch drops the quest, so it can be
/// taken again once the brooch is back.
#[test]
fn q119_last_imperial_prince() {
    let (mut world, _rx) = ti_world(74);
    let spirit = npc_here(&mut world, 31453);
    let devorin = npc_here(&mut world, 32009);
    talk(&mut world, spirit, Q119);
    event(&mut world, spirit, Q119, "31453-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q119), Some(0), "F176: no brooch");

    give_item(&mut world, PLAYER, 990_101, 7262, 1);
    talk(&mut world, spirit, Q119);
    event(&mut world, spirit, Q119, "31453-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q119), Some(1));
    crate::game_loop::character::inventory::take_items(&mut world, 1, PLAYER, 7262, -1);
    talk(&mut world, spirit, Q119);
    assert!(
        !quest_completed(&world, PLAYER, Q119),
        "F197: not completed"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q119), None);

    give_item(&mut world, PLAYER, 990_102, 7262, 1);
    talk(&mut world, spirit, Q119);
    event(&mut world, spirit, Q119, "31453-04.html");
    event(&mut world, devorin, Q119, "32009-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q119), Some(2));
    event(&mut world, spirit, Q119, "31453-11.html");
    assert!(quest_completed(&world, PLAYER, Q119));
}

/// 10273 → 10274. F197: the bird forms are offered only while 10273 runs.
#[test]
fn q10273_and_q10274_lekons_lessons() {
    let (mut world, _rx) = ti_world(75);
    let lekon = npc_here(&mut world, LEKON);
    talk(&mut world, lekon, Q10273);
    event(&mut world, lekon, Q10273, "32557-06.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10273), Some(1));
    event(&mut world, lekon, Q10273, "32557-09.html");
    for _ in 0..5 {
        kill(&mut world, 22614);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10273), Some(2));
    talk(&mut world, lekon, Q10273);
    assert!(quest_completed(&world, PLAYER, Q10273));
    assert_eq!(item_count(&world, PLAYER, 13553), 1, "the falcon's reward");
    event(&mut world, lekon, Q10273, "32557-10.html");
    assert_eq!(
        world
            .objects
            .get_component::<model::components::social::Quests>(&PLAYER)
            .unwrap()
            .0[Q10273]
            .get_int("transform"),
        0,
        "F197: no form after the quest"
    );

    set_level(&mut world, PLAYER, 75);
    talk(&mut world, lekon, Q10274);
    event(&mut world, lekon, Q10274, "32557-03.html");
    event(&mut world, lekon, Q10274, "32557-03.html");
    assert_eq!(
        item_count(&world, PLAYER, 13844),
        8,
        "F176: eight scrolls once"
    );
    for stone in [18684, 18684, 18684, 18687, 18687, 18687, 18690, 18690] {
        let oid = npc_here(&mut world, stone);
        crate::game_loop::quests::dispatch::notify_skill_see(
            &mut world,
            PLAYER,
            oid,
            stone,
            2630,
            1,
            &[oid],
        );
        assert!(game_loop::helpers::is_dead(&world, oid), "the stone breaks");
    }
    assert_eq!(item_count(&world, PLAYER, 13858), 3);
    talk(&mut world, lekon, Q10274);
    assert!(quest_completed(&world, PLAYER, Q10274));
}

/// 488 and 489: the Adventurer's dailies.
fn adventurer_daily(quest: &str, payer: i32, monster: i32, (item, needed): (i32, i64)) {
    let (mut world, _rx) = ti_world(75);
    let adventurer = npc_here(&mut world, ADVENTURER);
    let payer_oid = npc_here(&mut world, payer);
    talk(&mut world, adventurer, quest);
    event(&mut world, adventurer, quest, "32327-04.htm");
    for _ in 0..2000 {
        if quest_cond(&world, PLAYER, quest) == Some(2) {
            break;
        }
        kill(&mut world, monster);
    }
    assert_eq!(item_count(&world, PLAYER, item), needed);
    talk(&mut world, payer_oid, quest);
    assert!(quest_completed(&world, PLAYER, quest));
    assert_eq!(item_count(&world, PLAYER, item), 0);
}

#[test]
fn q488_wonders_of_caring() {
    adventurer_daily(Q488, 32880, 20965, (19500, 50));
}

#[test]
fn q489_in_this_quiet_place() {
    adventurer_daily(Q489, 31280, 21646, (19501, 77));
}

const Q551: &str = "Q00551_OlympiadStarter";
const Q553: &str = "Q00553_OlympiadUndefeated";
const MANAGER: i32 = 31688;

fn ennoble(world: &mut World) {
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .is_noble = true;
}

fn match_result(world: &mut World, won: bool) {
    let (winner, loser) = if won {
        (Some(PLAYER), None)
    } else {
        (None, Some(PLAYER))
    };
    crate::game_loop::quests::notify_olympiad_match_result(world, winner, loser);
}

/// 551: ten matches, won or lost, bring the three certificates; the full
/// reward ends it for the day. F176: only a noble starts it.
#[test]
fn q551_olympiad_starter() {
    let (mut world, _rx) = ti_world(76);
    let manager = npc_here(&mut world, MANAGER);
    talk(&mut world, manager, Q551);
    event(&mut world, manager, Q551, "31688-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q551), Some(0), "F176: not noble");
    ennoble(&mut world);
    talk(&mut world, manager, Q551);
    event(&mut world, manager, Q551, "31688-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q551), Some(1));
    for i in 0..10 {
        match_result(&mut world, i % 2 == 0);
    }
    for cert in [17238, 17239, 17240] {
        assert_eq!(item_count(&world, PLAYER, cert), 1);
    }
    talk(&mut world, manager, Q551);
    assert!(quest_completed(&world, PLAYER, Q551));
    assert_eq!(item_count(&world, PLAYER, 17169), 4);
    assert_eq!(item_count(&world, PLAYER, 21874), 5);
}

/// 553: a loss takes the streak back; ten wins in a row pay in full.
#[test]
fn q553_olympiad_undefeated() {
    let (mut world, _rx) = ti_world(76);
    ennoble(&mut world);
    let manager = npc_here(&mut world, MANAGER);
    talk(&mut world, manager, Q553);
    event(&mut world, manager, Q553, "31688-03.html");
    for _ in 0..4 {
        match_result(&mut world, true);
    }
    assert_eq!(item_count(&world, PLAYER, 17244), 1);
    match_result(&mut world, false);
    assert_eq!(item_count(&world, PLAYER, 17244), 0, "the streak is lost");
    for _ in 0..10 {
        match_result(&mut world, true);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q553), Some(2));
    talk(&mut world, manager, Q553);
    assert!(quest_completed(&world, PLAYER, Q553));
    assert_eq!(item_count(&world, PLAYER, 17169), 4);
}

/// The hook fires from a real match: the opponent falls, the match
/// resolves, and 553 counts the win.
#[test]
fn q553_counts_a_won_olympiad_match() {
    use crate::model::olympiad::{DEFAULT_POINTS, NobleStats, OlympiadMatch};
    const RIVAL: i32 = 7402;
    let (mut world, _rx) = ti_world(76);
    ennoble(&mut world);
    let manager = npc_here(&mut world, MANAGER);
    talk(&mut world, manager, Q553);
    event(&mut world, manager, Q553, "31688-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q553), Some(1));

    let _rival_rx = ingame_player(&mut world, 2, RIVAL, 600, 600, 0);
    world.olympiad.in_comp_period = true;
    for oid in [PLAYER, RIVAL] {
        world
            .olympiad
            .nobles
            .insert(oid, NobleStats::fresh(2, "N".into(), DEFAULT_POINTS));
        world.olympiad.in_competition.insert(oid);
    }
    world.olympiad.matches.push(OlympiadMatch {
        arena: 0,
        player_a: PLAYER,
        player_b: RIVAL,
        instance_id: 0,
        deadline_tick: world.tick + 100_000,
        return_a: (500, 500, 0),
        return_b: (600, 600, 0),
    });
    world
        .objects
        .get_component_mut::<model::components::stats::Vitals>(&RIVAL)
        .unwrap()
        .dead = true;
    world.scheduler.schedule(
        world.tick + 1,
        crate::scheduler::ScheduledTask::OlympiadMatchTick { arena: 0 },
    );
    advance_ticks(&mut world, 5);
    assert!(world.olympiad.matches.is_empty(), "match resolved");
    let streak = world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0[Q553]
        .get_int("undefeatable");
    assert_eq!(streak, 1);
}

const Q10419: &str = "Q10419_KekropusLetterKampfsWhereabouts";
const Q10420: &str = "Q10420_TheVarkaSilenosSupporters";
const Q10421: &str = "Q10421_AssassinationOfTheVarkaSilenosCommander";
const Q10422: &str = "Q10422_AssassinationOfTheVarkaSilenosChief";
const Q10424: &str = "Q10424_KekropusLetterBelosWhereabouts";
const Q10425: &str = "Q10425_TheKetraOrcSupporters";
const Q10426: &str = "Q10426_AssassinationOfTheKetraOrcCommander";
const Q10427: &str = "Q10427_AssassinationOfTheKetraOrcChief";
const ANDREI: i32 = 31292;
const HANSEN: i32 = 33853;
const LUGONNES: i32 = 33852;
const KAMPF: i32 = 27516;

/// The letter for one class and not the other, from Andrei or Gregory on
/// to the giant's minion at the front.
fn front_letter(
    world: &mut World,
    (race, class, giver): (i32, i32, i32),
    (id, quest): (i32, &str),
    other: (i32, &str),
    (minion, ext): (i32, &str),
) {
    set_level_race_class(world, PLAYER, 76, race, class);
    letter(world, other.0);
    assert_eq!(quest_cond(world, PLAYER, other.1), None, "the other letter");
    letter(world, id);
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2));
    let giver_npc = npc_here(world, giver);
    stand_at(world, giver_npc);
    let npc = npc_here(world, minion);
    event(world, giver_npc, quest, &format!("{giver}-03.{ext}"));
    assert_eq!(quest_cond(world, PLAYER, quest), Some(3));
    event(world, npc, quest, &format!("{minion}-02.{ext}"));
    assert!(quest_completed(world, PLAYER, quest));
}

/// A hundred each of the two embryos; every other kill calls one up, a
/// wizard for the casters, until that hundred is in (Kekropus') or for good
/// (Navari's: `keep_coming`).
fn embryos(
    world: &mut World,
    quest: &str,
    (shooter, wizard): (i32, i32),
    (soldier, caster): (i32, i32),
    keep_coming: bool,
) {
    kill(world, caster);
    assert_eq!(npc_count(world, wizard), 1, "a caster calls a wizard");
    kill(world, soldier);
    assert_eq!(npc_count(world, shooter), 1, "a soldier calls a shooter");
    for _ in 0..100 {
        kill(world, shooter);
    }
    let before = npc_count(world, shooter);
    kill(world, soldier);
    let more = usize::from(keep_coming);
    assert_eq!(
        npc_count(world, shooter),
        before + more,
        "after the hundred"
    );
    assert_eq!(quest_cond(world, PLAYER, quest), Some(1));
    for _ in 0..100 {
        kill(world, wizard);
    }
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2));
}

/// 10419 → 10420 → 10421 → 10422 for a fighter, paid in the stone of his
/// choice.
#[test]
fn q10419_to_q10422_the_varka_silenos() {
    let (mut world, _rx) = ti_world(76);
    front_letter(
        &mut world,
        (0, 88, ANDREI),
        (10419, Q10419),
        (10424, Q10424),
        (HANSEN, "html"),
    );
    let hansen = npc_here(&mut world, HANSEN);

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, hansen, Q10420);
    event(&mut world, hansen, Q10420, "33853-04.htm");
    embryos(&mut world, Q10420, (27514, 27515), (21350, 21355), false);
    event(&mut world, hansen, Q10420, "33853-07.html");
    assert!(quest_completed(&world, PLAYER, Q10420));

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, hansen, Q10421);
    event(&mut world, hansen, Q10421, "33853-04.htm");
    kill(&mut world, 27502);
    assert_eq!(quest_cond(&world, PLAYER, Q10421), Some(2));
    event(&mut world, hansen, Q10421, "reward_9552");
    assert_eq!(quest_cond(&world, PLAYER, Q10421), Some(2), "not a stone");
    event(&mut world, hansen, Q10421, "reward_9546");
    assert!(quest_completed(&world, PLAYER, Q10421));
    assert_eq!(item_count(&world, PLAYER, 9546), 15);

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, hansen, Q10422);
    event(&mut world, hansen, Q10422, "33853-03.htm");
    kill(&mut world, 27503);
    assert_eq!(quest_cond(&world, PLAYER, Q10422), Some(2));
    assert_eq!(npc_count(&mut world, KAMPF), 1, "Kampf turns up");
    event(&mut world, hansen, Q10422, "reward_9547");
    assert!(quest_completed(&world, PLAYER, Q10422));
    assert_eq!(item_count(&world, PLAYER, 9547), 15);
}

/// 10424 → 10425 → 10426 → 10427 for a wizard. F198: 10427 turned away a
/// player who skipped 10426 with Hansen's page, missing from its folder.
#[test]
fn q10424_to_q10427_the_ketra_orcs() {
    let (mut world, mut rx) = ti_world(76);
    front_letter(
        &mut world,
        (0, 94, ANDREI),
        (10424, Q10424),
        (10419, Q10419),
        (LUGONNES, "htm"),
    );
    let lugonnes = npc_here(&mut world, LUGONNES);

    set_level(&mut world, PLAYER, 81);
    talk(&mut world, lugonnes, Q10425);
    event(&mut world, lugonnes, Q10425, "33852-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10425), Some(1), "over 80");
    set_level(&mut world, PLAYER, 76);
    talk(&mut world, lugonnes, Q10425);
    event(&mut world, lugonnes, Q10425, "33852-04.htm");
    embryos(&mut world, Q10425, (27511, 27512), (21327, 21334), false);
    event(&mut world, lugonnes, Q10425, "33852-07.html");
    assert!(quest_completed(&world, PLAYER, Q10425));

    set_level(&mut world, PLAYER, 76);
    drain(&mut rx);
    talk(&mut world, lugonnes, Q10427);
    assert!(
        any_html(&mut rx).contains("Assassination Of The Ketra Orc Commander"),
        "F198"
    );
    talk(&mut world, lugonnes, Q10426);
    event(&mut world, lugonnes, Q10426, "33852-04.htm");
    kill(&mut world, 27500);
    event(&mut world, lugonnes, Q10426, "reward_9551");
    assert!(quest_completed(&world, PLAYER, Q10426));
    assert_eq!(item_count(&world, PLAYER, 9551), 15);

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, lugonnes, Q10427);
    event(&mut world, lugonnes, Q10427, "33852-03.htm");
    kill(&mut world, 27501);
    assert_eq!(npc_count(&mut world, KAMPF), 1, "Kampf turns up");
    event(&mut world, lugonnes, Q10427, "reward_9548");
    assert!(quest_completed(&world, PLAYER, Q10427));
}

const Q10521: &str = "Q10521_QueenNavarisLetterVarkaSilenosBarracks";
const Q10522: &str = "Q10522_TheDarkSecretOfVarkaSilenos";
const Q10523: &str = "Q10523_TheAssassinationOfTheVarkaSilenosCommander";
const Q10524: &str = "Q10524_TheAssassinationOfTheVarkaSilenosCommanderChief";
const Q10525: &str = "Q10525_QueenNavarisLetterKetraOrcOutpost";
const Q10526: &str = "Q10526_TheDarkSecretOfTheKetraOrcs";
const Q10527: &str = "Q10527_TheAssassinationOfTheKetraOrcCommander";
const Q10528: &str = "Q10528_TheAssassinationOfTheKetraOrcChief";
const GREGORY: i32 = 31279;
const ERTHEIA: i32 = 6;

/// Navari's 10521 → 10522 → 10523 → 10524 for a Ripper; Horus calls Kampf
/// as he falls.
#[test]
fn q10521_to_q10524_the_ertheia_at_varka() {
    let (mut world, _rx) = ti_world(76);
    front_letter(
        &mut world,
        (ERTHEIA, 186, GREGORY),
        (10521, Q10521),
        (10525, Q10525),
        (HANSEN, "htm"),
    );
    let hansen = npc_here(&mut world, HANSEN);

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, hansen, Q10522);
    event(&mut world, hansen, Q10522, "33853-04.htm");
    embryos(&mut world, Q10522, (27514, 27515), (21350, 21357), true);
    event(&mut world, hansen, Q10522, "33853-07.html");
    assert!(quest_completed(&world, PLAYER, Q10522));

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, hansen, Q10523);
    event(&mut world, hansen, Q10523, "33853-04.htm");
    kill(&mut world, 27502);
    event(&mut world, hansen, Q10523, "33853-07.html");
    assert!(quest_completed(&world, PLAYER, Q10523));

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, hansen, Q10524);
    event(&mut world, hansen, Q10524, "33853-04.htm");
    kill(&mut world, 27503);
    assert_eq!(quest_cond(&world, PLAYER, Q10524), Some(2));
    assert_eq!(npc_count(&mut world, KAMPF), 1, "Kampf answers");
    event(&mut world, hansen, Q10524, "33853-07.html");
    assert!(quest_completed(&world, PLAYER, Q10524));
}

/// Navari's 10525 → 10526 → 10527 → 10528 for a Stratomancer; Brakki calls
/// Belos. F199: 10527 turned away a player who skipped 10526 with a page
/// missing from its folder.
#[test]
fn q10525_to_q10528_the_ertheia_at_ketra() {
    let (mut world, mut rx) = ti_world(76);
    front_letter(
        &mut world,
        (ERTHEIA, 187, GREGORY),
        (10525, Q10525),
        (10521, Q10521),
        (LUGONNES, "htm"),
    );
    let lugonnes = npc_here(&mut world, LUGONNES);

    set_level(&mut world, PLAYER, 76);
    drain(&mut rx);
    talk(&mut world, lugonnes, Q10527);
    assert!(
        any_html(&mut rx).contains("The Dark Secret of the Ketra Orcs"),
        "F199"
    );
    talk(&mut world, lugonnes, Q10526);
    event(&mut world, lugonnes, Q10526, "33852-04.htm");
    embryos(&mut world, Q10526, (27511, 27512), (21327, 21329), true);
    event(&mut world, lugonnes, Q10526, "33852-07.html");
    assert!(quest_completed(&world, PLAYER, Q10526));

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, lugonnes, Q10527);
    event(&mut world, lugonnes, Q10527, "33852-04.htm");
    kill(&mut world, 27500);
    event(&mut world, lugonnes, Q10527, "33852-07.html");
    assert!(quest_completed(&world, PLAYER, Q10527));

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, lugonnes, Q10528);
    event(&mut world, lugonnes, Q10528, "33852-04.htm");
    kill(&mut world, 27501);
    assert_eq!(npc_count(&mut world, 27513), 1, "Belos answers");
    event(&mut world, lugonnes, Q10528, "33852-07.html");
    assert!(quest_completed(&world, PLAYER, Q10528));
}

const Q491: &str = "Q00491_InNominePatris";
const Q10370: &str = "Q10370_MenacingTimes";
const Q10371: &str = "Q10371_GraspThyPower";
const Q10372: &str = "Q10372_PurgatoryVolvere";
const GERKENSHTEIN: i32 = 33648;

/// Kills `npc_id` until the quest leaves `cond` (the drops are rolled).
fn kill_until(world: &mut World, quest: &str, npc_id: i32, cond: i32) {
    for _ in 0..2000 {
        if quest_cond(world, PLAYER, quest) != Some(cond) {
            return;
        }
        kill(world, npc_id);
    }
    panic!("{quest} stuck at cond {cond}");
}

/// 10370 → 10371 → 10372 for a human Duelist. F200: no step is skipped,
/// the 10371 reward is paid once, and Andrei pays only the stones offered.
#[test]
fn q10370_to_q10372_gerkenshtein() {
    let (mut world, _rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, 0, 88);
    let orven = npc_here(&mut world, 30857);
    let winonin = npc_here(&mut world, 30856);
    let andrei = npc_here(&mut world, ANDREI);
    let gerkenshtein = npc_here(&mut world, GERKENSHTEIN);

    talk(&mut world, winonin, Q10370);
    event(&mut world, winonin, Q10370, "30856-03.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10370), Some(1), "not an elf");
    talk(&mut world, orven, Q10370);
    event(&mut world, orven, Q10370, "30857-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10370), Some(1));
    event(&mut world, gerkenshtein, Q10370, "33648-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10370), Some(1), "F200");
    event(&mut world, andrei, Q10370, "31292-03.html");
    event(&mut world, gerkenshtein, Q10370, "33648-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10370), Some(3));
    kill_until(&mut world, Q10370, 21646, 3);
    assert_eq!(item_count(&world, PLAYER, 34765), 30);
    talk(&mut world, gerkenshtein, Q10370);
    assert!(quest_completed(&world, PLAYER, Q10370));

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, gerkenshtein, Q10371);
    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, gerkenshtein, Q10371, "33648-08.html");
    assert_eq!(item_count(&world, PLAYER, 57), adena, "F200: not yet");
    event(&mut world, gerkenshtein, Q10371, "33648-04.htm");
    for (id, n) in [(23181, 12), (23182, 12), (23183, 8), (23184, 8), (23185, 5)] {
        for _ in 0..n {
            kill(&mut world, id);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10371), Some(2));
    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, gerkenshtein, Q10371, "33648-08.html");
    assert!(quest_completed(&world, PLAYER, Q10371));
    let paid = item_count(&world, PLAYER, 57);
    assert_eq!(paid, adena + 484990);
    event(&mut world, gerkenshtein, Q10371, "33648-08.html");
    assert_eq!(item_count(&world, PLAYER, 57), paid, "F200: once");

    set_level(&mut world, PLAYER, 76);
    talk(&mut world, gerkenshtein, Q10372);
    event(&mut world, gerkenshtein, Q10372, "33648-04.htm");
    event(&mut world, gerkenshtein, Q10372, "33648-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10372), Some(1), "F200");
    kill_until(&mut world, Q10372, 23185, 1);
    event(&mut world, gerkenshtein, Q10372, "33648-07.html");
    assert_eq!(item_count(&world, PLAYER, 34767), 1, "the report");
    event(&mut world, andrei, Q10372, "giveReward_57");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10372),
        Some(3),
        "F200: not a stone"
    );
    event(&mut world, andrei, Q10372, "giveReward_9552");
    assert!(quest_completed(&world, PLAYER, Q10372));
    assert_eq!(item_count(&world, PLAYER, 9552), 15);
}

/// 491: fifty fragments a day for the awakened, paid once. F200.
#[test]
fn q491_in_nomine_patris() {
    let (mut world, _rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, 0, 148);
    let sirik = npc_here(&mut world, 33649);
    talk(&mut world, sirik, Q491);
    event(&mut world, sirik, Q491, "33649-04.htm");
    kill_until(&mut world, Q491, 23181, 1);
    assert_eq!(item_count(&world, PLAYER, 34768), 50);
    set_level(&mut world, PLAYER, 76);
    event(&mut world, sirik, Q491, "33649-06.html");
    assert!(quest_completed(&world, PLAYER, Q491));
    let sp = world.objects.get_component::<Player>(&PLAYER).unwrap().sp;
    event(&mut world, sirik, Q491, "33649-06.html");
    let again = world.objects.get_component::<Player>(&PLAYER).unwrap().sp;
    assert_eq!(again, sp, "F200: once a day");
}

const Q61: &str = "Q00061_LawEnforcement";
const Q764: &str = "Q00764_WeakeningTheVarkaSilenosForces";
const Q765: &str = "Q00765_WeakeningTheKetraOrcForces";
const Q901: &str = "Q00901_HowLavasaurusesAreMade";

/// The day is over: the daily may be taken again.
fn new_day(world: &mut World, quest: &str) {
    world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(quest)
        .unwrap()
        .vars
        .insert(crate::model::quest::RESTART_VAR.into(), "0".into());
}

/// 61: Liane, Pantheon's museum, Kekropus, then Eindburgh makes the
/// Inspector a Judicator. F201: not while another class is active.
#[test]
fn q61_law_enforcement() {
    let (mut world, _rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, 5, 135);
    let liane = npc_here(&mut world, 32222);
    let pantheon = npc_here(&mut world, 32972);
    let kekropus = npc_here(&mut world, 32138);
    let eindburgh = npc_here(&mut world, 32469);
    talk(&mut world, liane, Q61);
    event(&mut world, liane, Q61, "32222-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q61), Some(1));
    event(&mut world, pantheon, Q61, "teleport");
    assert_eq!(quest_cond(&world, PLAYER, Q61), Some(2));
    stand_at(&mut world, kekropus);
    event(&mut world, kekropus, Q61, "32138-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q61), Some(3));
    stand_at(&mut world, eindburgh);
    set_level_race_class(&mut world, PLAYER, 76, 5, 131);
    event(&mut world, eindburgh, Q61, "32469-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q61), Some(3), "F201");
    set_level_race_class(&mut world, PLAYER, 76, 5, 135);
    event(&mut world, eindburgh, Q61, "32469-08.html");
    assert!(quest_completed(&world, PLAYER, Q61));
    let class = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!(class.class_id, 136, "a Judicator");
}

/// 764 for a fighter: 150 General's Badges make tier 2. F201: after the
/// reset, the first talk offers it again.
#[test]
fn q764_weakening_the_varka_silenos_forces() {
    let (mut world, mut rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, 0, 88);
    let hansen = npc_here(&mut world, HANSEN);
    talk(&mut world, hansen, Q764);
    event(&mut world, hansen, Q764, "33853-04.htm");
    kill_until(&mut world, Q764, 21350, 1);
    assert_eq!(item_count(&world, PLAYER, 36674), 50);
    let have = item_count(&world, PLAYER, 36675);
    give_item(&mut world, PLAYER, 990_001, 36675, 150 - have);
    event(&mut world, hansen, Q764, "33853-06a.html");
    assert!(quest_completed(&world, PLAYER, Q764));
    assert_eq!(item_count(&world, PLAYER, 37393), 2, "tier 2");
    new_day(&mut world, Q764);
    drain(&mut rx);
    talk(&mut world, hansen, Q764);
    assert!(
        any_html(&mut rx).contains("33853-02.htm"),
        "F201: offered at once"
    );
}

/// 765 is the mages' Ketra daily; a fighter is sent away.
#[test]
fn q765_weakening_the_ketra_orc_forces() {
    let (mut world, _rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, 0, 88);
    let lugonnes = npc_here(&mut world, LUGONNES);
    talk(&mut world, lugonnes, Q765);
    event(&mut world, lugonnes, Q765, "33852-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q765), Some(1), "a fighter");
    set_level_race_class(&mut world, PLAYER, 76, 0, 94);
    talk(&mut world, lugonnes, Q765);
    event(&mut world, lugonnes, Q765, "33852-04.htm");
    kill_until(&mut world, Q765, 21324, 1);
    event(&mut world, lugonnes, Q765, "33852-06a.html");
    assert!(quest_completed(&world, PLAYER, Q765));
    assert_eq!(item_count(&world, PLAYER, 37393), 1);
}

/// 901: ten of each fragment, one totem a day. F201: the totem buttons pay
/// once.
#[test]
fn q901_how_lavasauruses_are_made() {
    let (mut world, _rx) = ti_world(76);
    let rooney = npc_here(&mut world, 32049);
    talk(&mut world, rooney, Q901);
    event(&mut world, rooney, Q901, "32049-12.html");
    assert_eq!(item_count(&world, PLAYER, 21899), 0, "F201: not yet");
    event(&mut world, rooney, Q901, "32049-04.htm");
    for lavasaurus in [18799, 18800, 18801, 18802] {
        for _ in 0..10 {
            kill(&mut world, lavasaurus);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q901), Some(1), "one kill more");
    kill(&mut world, 18799);
    assert_eq!(quest_cond(&world, PLAYER, Q901), Some(2));
    talk(&mut world, rooney, Q901);
    assert_eq!(item_count(&world, PLAYER, 21909), 0, "fragments taken");
    event(&mut world, rooney, Q901, "32049-12.html");
    assert!(quest_completed(&world, PLAYER, Q901));
    event(&mut world, rooney, Q901, "32049-12.html");
    assert_eq!(item_count(&world, PLAYER, 21899), 1, "F201: once");
}
