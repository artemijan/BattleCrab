//! Ertheia's levels 20–39: the two Letters from the Queen (10755, 10760,
//! on the ported `LetterQuest` base), Pio's Windy Hill line (10756–10758)
//! and Vorbos's line (10761–10764).

use super::ertheia_newbie_tests::{ERTHEIA_FIGHTER, PLAYER, complete, ertheia_world, npc_here};
use super::*;
use crate::game_loop::quests::dispatch;
use crate::game_loop::space::position::pos_of;

const Q10755: &str = "Q10755_LettersFromTheQueenWindyHill";
const Q10756: &str = "Q10756_AnInterdimensionalDraft";
const Q10757: &str = "Q10757_QuietingTheStorm";
const Q10758: &str = "Q10758_TheOathOfTheWind";
const Q10760: &str = "Q10760_LettersFromTheQueenOrcBarracks";
const Q10761: &str = "Q10761_AnOrcInLove";
const Q10762: &str = "Q10762_MarionetteSpirit";
const Q10763: &str = "Q10763_TerrifyingChertuba";
const Q10764: &str = "Q10764_FreeSpirit";

const LEVIAN: i32 = 30037;
const PIO: i32 = 33963;
const PIOTUR: i32 = 30597;
const VORBOS: i32 = 33966;
const HUMAN_FIGHTER: i32 = 0;
const HUMAN: i32 = 0;

fn kill(world: &mut World, npc_id: i32) -> i32 {
    let mob = npc_here(world, npc_id);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
    mob
}

fn has_question_mark(rx: &mut UnboundedReceiver<bytes::Bytes>) -> bool {
    drain(rx)
        .iter()
        .any(|p| p[0] == server_packets::opcodes::TUTORIAL_SHOW_QUESTION_MARK)
}

/// The letter's mark shows on level-up for an Ertheia in range and not for
/// anyone else; clicking it starts the quest with the Gludin scroll, the
/// popup's button teleports and takes the scroll, Levian hands over the
/// Windy Hill scroll and Pio pays. Abandoning the quest restarts it.
#[test]
fn q10755_letter_from_the_queen() {
    let (mut world, mut rx) = ertheia_world(19, ERTHEIA_FIGHTER);
    drain(&mut rx);
    set_level(&mut world, PLAYER, 20);
    dispatch::notify_level_changed(&mut world, PLAYER, 19, 20);
    assert!(has_question_mark(&mut rx), "the letter arrives");

    let (mut human, mut hrx) = ertheia_world(19, ERTHEIA_FIGHTER);
    set_level_race_class(&mut human, PLAYER, 20, HUMAN, HUMAN_FIGHTER);
    drain(&mut hrx);
    dispatch::notify_level_changed(&mut human, PLAYER, 19, 20);
    assert!(!has_question_mark(&mut hrx), "not for a human");

    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10755);
    assert_eq!(quest_cond(&world, PLAYER, Q10755), Some(1));
    assert_eq!(item_count(&world, PLAYER, 39491), 1, "the Gludin scroll");
    let popup = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::TUTORIAL_SHOW_HTML)
        .map(|p| String::from_utf8_lossy(&p).replace('\0', ""))
        .expect("the popup");
    assert!(popup.contains("Q10755_teleport"), "{popup}");

    dispatch::handle_tutorial_bypass(&mut world, 1, "Q10755_teleport", true);
    assert_eq!(
        pos_of(&world, PLAYER).map(|p| p.0),
        Some(-79816),
        "in Gludin"
    );
    assert_eq!(item_count(&world, PLAYER, 39491), 0, "scroll used");
    assert_eq!(quest_cond(&world, PLAYER, Q10755), Some(2));

    let levian = npc_here(&mut world, LEVIAN);
    let pio = npc_here(&mut world, PIO);
    event(&mut world, levian, Q10755, "30037-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10755), Some(3));
    assert_eq!(
        item_count(&world, PLAYER, 39492),
        1,
        "the Windy Hill scroll"
    );

    // Abandoning restarts it, without the scrolls.
    let mut body = PacketWriter::new();
    body.write_i32(10755);
    drain(&mut rx);
    dispatch::handle_request_quest_abort(&mut world, 1, &body.into_bytes());
    assert_eq!(
        quest_cond(&world, PLAYER, Q10755),
        Some(1),
        "cannot be deleted"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::THIS_QUEST_CANNOT_BE_DELETED)
    );
    assert_eq!(item_count(&world, PLAYER, 39492), 0);

    // Any bypass moves cond 1 on, as in Java; then through to Pio.
    dispatch::handle_tutorial_bypass(&mut world, 1, "tutorial_close", true);
    assert_eq!(quest_cond(&world, PLAYER, Q10755), Some(2));
    event(&mut world, levian, Q10755, "30037-03.html");
    event(&mut world, pio, Q10755, "33963-03.html");
    assert!(quest_completed(&world, PLAYER, Q10755));
}

/// The second letter (10760) waits for level 30; closing the popup instead
/// of teleporting keeps the scroll and still moves the quest on.
#[test]
fn q10760_letter_waits_for_level_30() {
    let (mut world, mut rx) = ertheia_world(29, ERTHEIA_FIGHTER);
    drain(&mut rx);
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10760);
    assert_eq!(quest_cond(&world, PLAYER, Q10760), None, "too low");
    set_level(&mut world, PLAYER, 30);
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10760);
    assert_eq!(quest_cond(&world, PLAYER, Q10760), Some(1));
    let levian = npc_here(&mut world, LEVIAN);
    let piotur = npc_here(&mut world, PIOTUR);
    dispatch::handle_tutorial_bypass(&mut world, 1, "tutorial_close", true);
    assert_eq!(
        item_count(&world, PLAYER, 39486),
        1,
        "no teleport, scroll kept"
    );
    event(&mut world, levian, Q10760, "30037-03.html");
    event(&mut world, piotur, Q10760, "30597-03.html");
    assert!(quest_completed(&world, PLAYER, Q10760));
}

/// Round 5: the mark starts only a new letter. A sent mark id for a letter
/// under way or finished gives no second Gludin scroll.
#[test]
fn a_letter_mark_starts_only_a_new_letter() {
    let (mut world, _rx) = ertheia_world(20, ERTHEIA_FIGHTER);
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10755);
    assert_eq!(quest_cond(&world, PLAYER, Q10755), Some(1));
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10755);
    assert_eq!(
        item_count(&world, PLAYER, 39491),
        1,
        "one scroll while under way"
    );

    let levian = npc_here(&mut world, LEVIAN);
    let pio = npc_here(&mut world, PIO);
    dispatch::handle_tutorial_bypass(&mut world, 1, "tutorial_close", true);
    event(&mut world, levian, Q10755, "30037-03.html");
    event(&mut world, pio, Q10755, "33963-03.html");
    assert!(quest_completed(&world, PLAYER, Q10755));
    set_level(&mut world, PLAYER, 20);
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10755);
    assert_eq!(item_count(&world, PLAYER, 39491), 0, "none once finished");
    assert!(quest_completed(&world, PLAYER, Q10755));
}

/// Round 5: 10756 and 10770 call Java's `giveItemRandomly` without the NPC,
/// so a champion's kill brings one wind or fragment, not the champion's
/// multiple.
#[test]
fn q10756_and_q10770_drops_take_no_champion_bonus() {
    for (quest, giver, start, level, mob, item) in [
        (Q10756, PIO, "33963-05.htm", 20, 20078, 39493),
        (Q10770, 30673, "30673-05.htm", 40, 20213, 39711),
    ] {
        let (mut world, _rx) = ertheia_world(level, ERTHEIA_FIGHTER);
        world.cfg.champion = data::config::ChampionConfig {
            enable: true,
            rewards_amount: 5.0,
            ..Default::default()
        };
        world.cfg.rates.quest_item_drop_amount_multiplier = 1.0;
        let giver = npc_here(&mut world, giver);
        talk(&mut world, giver, quest);
        event(&mut world, giver, quest, start);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");

        let mob = npc_here(&mut world, mob);
        world
            .objects
            .get_component_mut::<model::npc::Npc>(&mob)
            .unwrap()
            .champion = true;
        // Every roll of the kill hits, the quest's included.
        world.force_rolls([0; 1000]);
        game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
        world.clear_forced_rolls();
        assert_eq!(item_count(&world, PLAYER, item), 1, "{quest}");
    }
}

/// Pio's line: thirty winds, then five vortexes and a Windima, then the
/// summoned Windima. F167: a second summon while it lives does nothing.
#[test]
fn q10756_to_q10758_windy_hill() {
    let (mut world, mut rx) = ertheia_world(20, ERTHEIA_FIGHTER);
    let pio = npc_here(&mut world, PIO);
    drain(&mut rx);
    talk(&mut world, pio, Q10756);
    assert!(!any_html(&mut rx).is_empty());
    event(&mut world, pio, Q10756, "33963-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10756), Some(1));
    give_item(&mut world, PLAYER, 990_201, 39493, 29);
    for _ in 0..200 {
        if quest_cond(&world, PLAYER, Q10756) == Some(2) {
            break;
        }
        kill(&mut world, 20078);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10756), Some(2));
    event(&mut world, pio, Q10756, "33963-08.html");
    assert!(quest_completed(&world, PLAYER, Q10756));

    set_level(&mut world, PLAYER, 24);
    talk(&mut world, pio, Q10757);
    event(&mut world, pio, Q10757, "33963-05.htm");
    for _ in 0..6 {
        kill(&mut world, 23417);
    }
    assert_eq!(
        quest_cond(&world, PLAYER, Q10757),
        Some(1),
        "no Windima yet"
    );
    kill(&mut world, 23419);
    assert_eq!(quest_cond(&world, PLAYER, Q10757), Some(2));
    event(&mut world, pio, Q10757, "33963-08.html");
    assert!(quest_completed(&world, PLAYER, Q10757));

    set_level(&mut world, PLAYER, 28);
    talk(&mut world, pio, Q10758);
    event(&mut world, pio, Q10758, "33963-03.htm");
    let before = world.npcs_by_id.get(&27522).map_or(0, Vec::len);
    event(&mut world, pio, Q10758, "SPAWN");
    event(&mut world, pio, Q10758, "SPAWN");
    let windimas = world.npcs_by_id.get(&27522).cloned().unwrap_or_default();
    assert_eq!(windimas.len(), before + 1, "F167: one at a time");
    game_loop::npc::death::npc_do_die(&mut world, *windimas.last().unwrap(), PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10758), Some(2));
    event(&mut world, pio, Q10758, "33963-06.html");
    assert!(quest_completed(&world, PLAYER, Q10758));
}

/// Vorbos's line: thirty Turek orcs, the Marionette's key, Chertuba's key,
/// and ten freed spirits; a non-Ertheia is turned away.
#[test]
fn q10761_to_q10764_vorbos() {
    let (mut world, _rx) = ertheia_world(30, ERTHEIA_FIGHTER);
    let vorbos = npc_here(&mut world, VORBOS);
    talk(&mut world, vorbos, Q10761);
    event(&mut world, vorbos, Q10761, "33966-05.htm");
    for _ in 0..29 {
        kill(&mut world, 20494);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10761), Some(1));
    kill(&mut world, 20546);
    assert_eq!(quest_cond(&world, PLAYER, Q10761), Some(2));
    event(&mut world, vorbos, Q10761, "33966-08.html");
    assert!(quest_completed(&world, PLAYER, Q10761));

    set_level(&mut world, PLAYER, 34);
    talk(&mut world, vorbos, Q10762);
    event(&mut world, vorbos, Q10762, "33966-03.htm");
    for _ in 0..50 {
        if quest_cond(&world, PLAYER, Q10762) == Some(2) {
            break;
        }
        kill(&mut world, 23418);
    }
    assert_eq!(item_count(&world, PLAYER, 39488), 1);
    event(&mut world, vorbos, Q10762, "33966-06.html");
    assert!(quest_completed(&world, PLAYER, Q10762));

    // `set_level` leaves the exp at 0, so each reward re-levels the player.
    set_level(&mut world, PLAYER, 34);
    talk(&mut world, vorbos, Q10763);
    event(&mut world, vorbos, Q10763, "33966-03.htm");
    kill(&mut world, 23422);
    assert_eq!(quest_cond(&world, PLAYER, Q10763), Some(2));
    event(&mut world, vorbos, Q10763, "33966-06.html");
    assert!(quest_completed(&world, PLAYER, Q10763));

    set_level(&mut world, PLAYER, 38);
    talk(&mut world, vorbos, Q10764);
    event(&mut world, vorbos, Q10764, "33966-03.htm");
    assert_eq!(item_count(&world, PLAYER, 39490), 10, "the key bundle");
    for i in 0..10 {
        let spirit = npc_here(&mut world, if i % 2 == 0 { 33964 } else { 33965 });
        talk(&mut world, spirit, Q10764);
        assert!(
            world
                .objects
                .get_component::<model::npc::Npc>(&spirit)
                .is_none(),
            "the chained spirit leaves"
        );
    }
    assert_eq!(item_count(&world, PLAYER, 39518), 10);
    assert!(
        world.npcs_by_id.get(&33968).is_some_and(|v| !v.is_empty()),
        "a freed wind spirit appears"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10764), Some(2));
    event(&mut world, vorbos, Q10764, "33966-06.html");
    assert!(quest_completed(&world, PLAYER, Q10764));
    assert!(
        world.npcs_by_id.get(&33967).is_some_and(|v| !v.is_empty()),
        "the Sylph"
    );

    // Not for a human.
    let (mut human, mut hrx) = ertheia_world(40, ERTHEIA_FIGHTER);
    set_level_race_class(&mut human, PLAYER, 40, HUMAN, HUMAN_FIGHTER);
    let v = npc_here(&mut human, VORBOS);
    drain(&mut hrx);
    talk(&mut human, v, Q10761);
    assert!(any_html(&mut hrx).contains("Vorbos"));
    assert_eq!(quest_cond(&human, PLAYER, Q10761), None);
}

const Q10769: &str = "Q10769_LettersFromTheQueenCrumaTowerPart1";
const Q10770: &str = "Q10770_InSearchOfTheGrail";

/// Navari's level-40 letter: Sylvain, then Lorain pays with two C-grade
/// enchant scrolls; Lorain's grail hunt for Janssen follows.
#[test]
fn q10769_and_q10770_cruma_tower() {
    let (mut world, mut rx) = ertheia_world(40, ERTHEIA_FIGHTER);
    drain(&mut rx);
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10769);
    assert_eq!(item_count(&world, PLAYER, 39593), 1, "the Dion scroll");
    dispatch::handle_tutorial_bypass(&mut world, 1, "Q10769_teleport", true);
    assert_eq!(pos_of(&world, PLAYER).map(|p| p.0), Some(16014), "in Dion");
    let sylvain = npc_here(&mut world, 30070);
    let lorain = npc_here(&mut world, 30673);
    let janssen = npc_here(&mut world, 30484);
    event(&mut world, sylvain, Q10769, "30070-03.html");
    assert_eq!(item_count(&world, PLAYER, 39594), 1, "the Cruma scroll");
    event(&mut world, lorain, Q10769, "30673-03.html");
    assert!(quest_completed(&world, PLAYER, Q10769));
    assert_eq!(
        (
            item_count(&world, PLAYER, 951),
            item_count(&world, PLAYER, 952)
        ),
        (1, 1)
    );

    set_level(&mut world, PLAYER, 40);
    talk(&mut world, lorain, Q10770);
    event(&mut world, lorain, Q10770, "30673-05.htm");
    for _ in 0..500 {
        if quest_cond(&world, PLAYER, Q10770) == Some(2) {
            break;
        }
        kill(&mut world, 20213);
    }
    assert_eq!(item_count(&world, PLAYER, 39711), 20);
    event(&mut world, janssen, Q10770, "30484-02.html");
    event(&mut world, janssen, Q10770, "30484-04.html");
    assert!(quest_completed(&world, PLAYER, Q10770));
}

const Q10771: &str = "Q10771_VolatilePower";
const Q10772: &str = "Q10772_ReportsFromCrumaTowerPart1";
const Q10774: &str = "Q10774_LettersFromTheQueenCrumaTowerPart2";
const Q10775: &str = "Q10775_InSearchOfAnAncientGiant";
const Q10776: &str = "Q10776_TheWrathOfTheGiants";
const Q10777: &str = "Q10777_ReportsFromCrumaTowerPart2";

/// Put the player at `oid`'s spot (the letters teleport them away, and the
/// owls appear at fixed spots).
fn stand_at(world: &mut World, oid: i32) {
    let (x, y, z) = pos_of(world, oid).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (x, y, z);
}

fn live(world: &World, npc_id: i32) -> Vec<i32> {
    world.npcs_by_id.get(&npc_id).cloned().unwrap_or_default()
}

/// Janssen's fragments ground in the hidden crushers: each grinds one to
/// three, calls three eaters and burns out (F173: once per crusher); then
/// the owl carries the report (10772).
#[test]
fn q10771_and_q10772_crushers_and_the_owl() {
    let (mut world, mut rx) = ertheia_world(45, ERTHEIA_FIGHTER);
    complete(&mut world, Q10770);
    let janssen = npc_here(&mut world, 30484);
    talk(&mut world, janssen, Q10771);
    event(&mut world, janssen, Q10771, "30484-05.htm");
    assert_eq!(item_count(&world, PLAYER, 39713), 20);

    let crusher = npc_here(&mut world, 33990);
    talk(&mut world, crusher, Q10771);
    let ground = item_count(&world, PLAYER, 39714);
    assert!((1..=3).contains(&ground), "{ground}");
    assert_eq!(live(&world, 27533).len(), 3, "three Fragment Eaters");
    talk(&mut world, crusher, Q10771);
    assert_eq!(item_count(&world, PLAYER, 39714), ground, "F173: once");
    assert_eq!(live(&world, 27533).len(), 3);
    advance_ticks(&mut world, 60);
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&crusher)
            .is_none(),
        "the crusher burns out"
    );
    while quest_cond(&world, PLAYER, Q10771) == Some(1) {
        let c = npc_here(&mut world, 33990);
        talk(&mut world, c, Q10771);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10771), Some(3));
    event(&mut world, janssen, Q10771, "30484-08.html");
    assert!(quest_completed(&world, PLAYER, Q10771));

    set_level(&mut world, PLAYER, 45);
    talk(&mut world, janssen, Q10772);
    event(&mut world, janssen, Q10772, "30484-06.htm");
    event(&mut world, janssen, Q10772, "spawn_owl");
    let owls = live(&world, 33991);
    assert_eq!(owls.len(), 1);
    drain(&mut rx);
    stand_at(&mut world, owls[0]);
    event(&mut world, owls[0], Q10772, "despawn_owl");
    assert_eq!(quest_cond(&world, PLAYER, Q10772), Some(2));
    advance_ticks(&mut world, 50);
    assert!(live(&world, 33991).is_empty(), "the owl flies off");
    stand_at(&mut world, janssen);
    event(&mut world, janssen, Q10772, "30484-09.html");
    assert!(quest_completed(&world, PLAYER, Q10772));
}

/// Navari's level-46 letter (Sylvain, Rombel), Rombel's forty energies,
/// Narsides woken and put down (F174), and Belkadhi's owl.
#[test]
fn q10774_to_q10777_the_giants() {
    let (mut world, mut rx) = ertheia_world(46, ERTHEIA_FIGHTER);
    drain(&mut rx);
    dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10774);
    dispatch::handle_tutorial_bypass(&mut world, 1, "Q10774_teleport", true);
    let sylvain = npc_here(&mut world, 30070);
    stand_at(&mut world, sylvain);
    let rombel = npc_here(&mut world, 30487);
    let belkadhi = npc_here(&mut world, 30485);
    event(&mut world, sylvain, Q10774, "30070-03.html");
    event(&mut world, rombel, Q10774, "30487-03.html");
    assert!(quest_completed(&world, PLAYER, Q10774));

    set_level(&mut world, PLAYER, 46);
    talk(&mut world, rombel, Q10775);
    event(&mut world, rombel, Q10775, "30487-05.htm");
    for _ in 0..40 {
        kill(&mut world, 20221);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10775), Some(2));
    event(&mut world, belkadhi, Q10775, "30485-04.html");
    assert!(quest_completed(&world, PLAYER, Q10775));

    set_level(&mut world, PLAYER, 46);
    talk(&mut world, belkadhi, Q10776);
    event(&mut world, belkadhi, Q10776, "30485-03.htm");
    let device = npc_here(&mut world, 32366);
    event(&mut world, device, Q10776, "spawn_narsides");
    assert_eq!(quest_cond(&world, PLAYER, Q10776), Some(2));
    let narsides = live(&world, 33992);
    assert_eq!(narsides.len(), 1);
    event(&mut world, device, Q10776, "spawn_narsides");
    assert_eq!(live(&world, 33992).len(), 1, "the device is claimed");
    stand_at(&mut world, narsides[0]);
    event(&mut world, narsides[0], Q10776, "33992-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10776), Some(3));
    event(&mut world, narsides[0], Q10776, "spawn_mob");
    advance_ticks(&mut world, 70);
    assert_eq!(
        live(&world, 27535).len(),
        4,
        "two called, and two of his own"
    );
    let master = live(&world, 27534);
    assert_eq!(master.len(), 1, "the enraged Narsides");
    assert!(live(&world, 33992).is_empty());
    game_loop::npc::death::npc_do_die(&mut world, master[0], PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10776), Some(4));
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&device)
            .map(|n| n.script_value),
        Some(0),
        "the device is free again"
    );
    stand_at(&mut world, belkadhi);
    event(&mut world, belkadhi, Q10776, "30485-08.html");
    assert!(quest_completed(&world, PLAYER, Q10776));

    set_level(&mut world, PLAYER, 46);
    talk(&mut world, belkadhi, Q10777);
    event(&mut world, belkadhi, Q10777, "30485-06.htm");
    event(&mut world, belkadhi, Q10777, "summon");
    let owls = live(&world, 33991);
    assert_eq!(owls.len(), 1);
    stand_at(&mut world, owls[0]);
    event(&mut world, owls[0], Q10777, "despawn");
    assert_eq!(quest_cond(&world, PLAYER, Q10777), Some(2));
    stand_at(&mut world, belkadhi);
    event(&mut world, belkadhi, Q10777, "30485-09.html");
    assert!(quest_completed(&world, PLAYER, Q10777));
}
