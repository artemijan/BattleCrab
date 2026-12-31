//! Level 82: the Beast Farm (19, 20, 631) and Winds of Change with its
//! two sequels (237–239). Level 84: Completely Lost (454).

use super::*;
use crate::game_loop::testutils::story::{
    PLAYER, beside, created, give_quest, kill, kill_until, new_day, npc_here, ti_world,
};

const TUNATUN: i32 = 31537;
const Q19: &str = "Q00019_GoToThePastureland";

/// Vladimir's veal to Tunatun. F176: the start button does nothing below
/// 82. F205: Tunatun pays only a player on the quest.
#[test]
fn q19_go_to_the_pastureland() {
    let (mut world, _rx) = ti_world(81);
    let vladimir = npc_here(&mut world, 31302);
    let tunatun = npc_here(&mut world, TUNATUN);
    created(&mut world, Q19);
    event(&mut world, vladimir, Q19, "31302-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q19), Some(0), "F176: 82 first");
    give_item(&mut world, PLAYER, 9_000_001, 15532, 1);
    event(&mut world, tunatun, Q19, "31537-02.htm");
    assert_eq!(item_count(&world, PLAYER, 57), 0, "F205: not on the quest");

    set_level(&mut world, PLAYER, 82);
    talk(&mut world, vladimir, Q19);
    event(&mut world, vladimir, Q19, "31302-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q19), Some(1));
    let adena = item_count(&world, PLAYER, 57);
    talk(&mut world, tunatun, Q19);
    event(&mut world, tunatun, Q19, "31537-02.htm");
    assert!(quest_completed(&world, PLAYER, Q19));
    assert_eq!(item_count(&world, PLAYER, 57), adena + 299_928);
    assert_eq!(item_count(&world, PLAYER, 15532), 0);
}

const Q20: &str = "Q00020_BringUpWithLove";

/// Tunatun trades the Jewel of Innocence for a Water Crystal (the jewel
/// itself comes from taming: `area_scripts_tests`).
#[test]
fn q20_bring_up_with_love() {
    let (mut world, _rx) = ti_world(81);
    let tunatun = npc_here(&mut world, TUNATUN);
    created(&mut world, Q20);
    event(&mut world, tunatun, Q20, "31537-11.html");
    assert_eq!(quest_cond(&world, PLAYER, Q20), Some(0), "F176: 82 first");
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, tunatun, Q20);
    event(&mut world, tunatun, Q20, "31537-11.html");
    assert_eq!(quest_cond(&world, PLAYER, Q20), Some(1));
    give_item(&mut world, PLAYER, 9_000_001, 15533, 1);
    event(&mut world, tunatun, Q20, "31537-16.html");
    assert!(!quest_completed(&world, PLAYER, Q20), "cond 2 first");
    give_quest(&mut world, PLAYER, Q20, "2");
    event(&mut world, tunatun, Q20, "31537-16.html");
    assert!(quest_completed(&world, PLAYER, Q20));
    assert_eq!(item_count(&world, PLAYER, 9553), 1);
    assert_eq!(item_count(&world, PLAYER, 15533), 0);
}

const Q631: &str = "Q00631_DeliciousTopChoiceMeat";

/// 120 Prime Meat buy one of Tunatun's prizes, again and again. F176: the
/// accept button does not restart a quest under way.
#[test]
fn q631_delicious_top_choice_meat() {
    let (mut world, _rx) = ti_world(82);
    let tunatun = npc_here(&mut world, TUNATUN);
    talk(&mut world, tunatun, Q631);
    event(&mut world, tunatun, Q631, "quest_accept");
    assert_eq!(quest_cond(&world, PLAYER, Q631), Some(1));
    kill_until(&mut world, Q631, 18893, 1);
    assert_eq!(item_count(&world, PLAYER, 15534), 120);
    event(&mut world, tunatun, Q631, "quest_accept");
    assert_eq!(quest_cond(&world, PLAYER, Q631), Some(2), "F176");
    world.force_rolls([6]); // two Golden Spice Crates
    event(&mut world, tunatun, Q631, "31537-06.html");
    assert_eq!(item_count(&world, PLAYER, 15534), 0);
    assert_eq!(item_count(&world, PLAYER, 15482), 1);
    assert_eq!(
        quest_cond(&world, PLAYER, Q631),
        None,
        "over; take it again"
    );
}

const Q237: &str = "Q00237_WindsOfChange";
const Q238: &str = "Q00238_SuccessFailureOfBusiness";
const Q239: &str = "Q00239_WontYouJoinUs";
const HELVETICA: i32 = 32641;
const ATHENIA: i32 = 32643;

/// Flauen to Iason, Roman and Morelyn, then Iason's letter to Helvetica or
/// Athenia, whose rewards open 238 or 239 (and close the other).
fn winds_of_change(world: &mut World, letter: &str) {
    let flauen = npc_here(world, 30899);
    let iason = npc_here(world, 30969);
    let roman = npc_here(world, 30897);
    let morelyn = npc_here(world, 30925);
    talk(world, flauen, Q237);
    event(world, flauen, Q237, "30899-06.html");
    assert_eq!(item_count(world, PLAYER, 14862), 1);
    talk(world, iason, Q237);
    event(world, iason, Q237, "30969-02.html");
    event(world, iason, Q237, "30969-05.html");
    talk(world, roman, Q237);
    event(world, roman, Q237, "30897-03.html");
    talk(world, morelyn, Q237);
    event(world, morelyn, Q237, "30925-03.html");
    assert_eq!(quest_cond(world, PLAYER, Q237), Some(4));
    talk(world, iason, Q237);
    event(world, iason, Q237, letter);
}

/// F205: Helvetica's and Athenia's reward buttons pay only the player
/// carrying their letter, once.
#[test]
fn q237_winds_of_change() {
    let (mut world, _rx) = ti_world(82);
    let helvetica = npc_here(&mut world, HELVETICA);
    let athenia = npc_here(&mut world, ATHENIA);
    created(&mut world, Q237);
    event(&mut world, helvetica, Q237, "32641-02.html");
    assert_eq!(item_count(&world, PLAYER, 14865), 0, "F205: not before");
    winds_of_change(&mut world, "30969-10.html");
    assert_eq!(quest_cond(&world, PLAYER, Q237), Some(6));
    event(&mut world, helvetica, Q237, "32641-02.html");
    assert_eq!(
        item_count(&world, PLAYER, 14865),
        0,
        "F205: Athenia's letter"
    );
    talk(&mut world, athenia, Q237);
    event(&mut world, athenia, Q237, "32643-02.html");
    assert!(quest_completed(&world, PLAYER, Q237));
    assert_eq!(item_count(&world, PLAYER, 14866), 1);
    event(&mut world, athenia, Q237, "32643-02.html");
    assert_eq!(item_count(&world, PLAYER, 14866), 1, "F205: once");
}

/// 238: ten pieces from the braziers, then twenty fragments; 239 is shut.
/// F205: the pieces go at the button, so a closed page does not strand the
/// player.
#[test]
fn q238_success_failure_of_business() {
    let (mut world, _rx) = ti_world(82);
    let helvetica = npc_here(&mut world, HELVETICA);
    let athenia = npc_here(&mut world, ATHENIA);
    winds_of_change(&mut world, "30969-09.html");
    talk(&mut world, helvetica, Q237);
    event(&mut world, helvetica, Q237, "32641-02.html");
    assert!(quest_completed(&world, PLAYER, Q237));
    set_level(&mut world, PLAYER, 82);

    talk(&mut world, helvetica, Q238);
    event(&mut world, helvetica, Q238, "32641-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q238), Some(1));
    for _ in 0..10 {
        kill(&mut world, 18806);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q238), Some(2));
    talk(&mut world, helvetica, Q238);
    talk(&mut world, helvetica, Q238);
    assert_eq!(item_count(&world, PLAYER, 14867), 10, "F205: still held");
    event(&mut world, helvetica, Q238, "32641-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q238), Some(3));
    assert_eq!(item_count(&world, PLAYER, 14867), 0);
    kill_until(&mut world, Q238, 22659, 3);
    talk(&mut world, helvetica, Q238);
    assert!(quest_completed(&world, PLAYER, Q238));
    assert_eq!(
        item_count(&world, PLAYER, 14865),
        0,
        "the Vicinity is spent"
    );

    set_level(&mut world, PLAYER, 82);
    created(&mut world, Q239);
    event(&mut world, athenia, Q239, "32643-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q239),
        Some(0),
        "F176: 238 shuts 239"
    );
}

/// 239 the same at Athenia, from her certificate.
#[test]
fn q239_wont_you_join_us() {
    let (mut world, _rx) = ti_world(82);
    let athenia = npc_here(&mut world, ATHENIA);
    winds_of_change(&mut world, "30969-10.html");
    talk(&mut world, athenia, Q237);
    event(&mut world, athenia, Q237, "32643-02.html");
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, athenia, Q239);
    event(&mut world, athenia, Q239, "32643-03.html");
    for _ in 0..10 {
        kill(&mut world, 18805);
    }
    talk(&mut world, athenia, Q239);
    event(&mut world, athenia, Q239, "32643-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q239), Some(3));
    kill_until(&mut world, Q239, 22656, 3);
    talk(&mut world, athenia, Q239);
    assert!(quest_completed(&world, PLAYER, Q239));
    assert_eq!(item_count(&world, PLAYER, 14866), 0);
}

const Q454: &str = "Q00454_CompletelyLost";
pub(super) const SOLDIER: i32 = 32738;
pub(super) const ERMIAN: i32 = 32736;

pub(super) type Outbox = tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>;

/// `player`'s memo state, -1 when the quest is not under way.
pub(super) fn memo(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<model::components::social::Quests>(&player)
        .and_then(|q| q.0.get(Q454))
        .filter(|q| q.is_started())
        .map_or(-1, |q| q.get_int(model::quest::MEMO_VAR))
}

/// `player` presses `button` on `npc`'s page, or opens the quest with "".
pub(super) fn press(world: &mut World, player: i32, npc: i32, button: &str) {
    let client = game_loop::helpers::client_for_player(world, player).unwrap();
    let script = format!("npc_{npc}_Script {Q454} {button}");
    bypass(world, client, script.trim_end());
}

/// `size` players of 84 beside an Injured Soldier.
pub(super) fn by_the_soldier(size: i32) -> (World, i32, Vec<Outbox>) {
    let (mut world, rx) = ti_world(84);
    let mut rxs = vec![rx];
    let soldier = beside(&mut world, SOLDIER);
    let (x, y, z) = at(&world, PLAYER);
    for i in 1..size {
        rxs.push(ingame_player(
            &mut world,
            1 + i.cast_unsigned(),
            PLAYER + i,
            x,
            y,
            z,
        ));
        set_level(&mut world, PLAYER + i, 84);
    }
    (world, soldier, rxs)
}

pub(super) fn take_up(world: &mut World, player: i32, soldier: i32) {
    press(world, player, soldier, "");
    press(world, player, soldier, "32738-04.htm");
}

/// The soldier is told of a party made after he asked for one, all of it
/// comes along, and he thanks Ermian's rescuers. F176, F209.
#[test]
fn q454_the_soldier_is_saved() {
    let (mut world, soldier, mut rxs) = by_the_soldier(3);
    set_level(&mut world, PLAYER, 83);
    take_up(&mut world, PLAYER, soldier);
    assert_eq!(memo(&world, PLAYER), -1, "F176: 84 first");
    set_level(&mut world, PLAYER, 84);
    take_up(&mut world, PLAYER, soldier);
    assert_eq!(memo(&world, PLAYER), 1);
    take_up(&mut world, PLAYER + 1, soldier);
    assert_eq!(memo(&world, PLAYER + 1), -1, "he is promised to another");
    press(&mut world, PLAYER, soldier, "agree1");
    assert_eq!(memo(&world, PLAYER), 1, "not alone");
    make_party(
        &mut world,
        &[PLAYER, PLAYER + 1, PLAYER + 2],
        LootRule::FindersKeepers,
    );
    take_up(&mut world, PLAYER + 1, soldier);
    press(&mut world, PLAYER, soldier, "agree2");
    assert_eq!(memo(&world, PLAYER), 2);
    assert_eq!(memo(&world, PLAYER + 1), 2, "F209: the late party too");
    assert_eq!(memo(&world, PLAYER + 2), -1, "who never asked");

    drain(&mut rxs[0]);
    seconds(&mut world, 61);
    assert!(
        says(&drain(&mut rxs[0]), 1_801_169),
        "Is it still long off?"
    );
    let ermian = beside(&mut world, ERMIAN);
    seconds(&mut world, 3);
    assert_eq!((memo(&world, PLAYER), memo(&world, PLAYER + 1)), (4, 4));
    seconds(&mut world, 5);
    assert!(says(&drain(&mut rxs[0]), 1_801_177), "Sob~");
    assert!(npcs_of(&mut world, SOLDIER).is_empty(), "he goes home");
    for player in [PLAYER, PLAYER + 1] {
        press(&mut world, player, ermian, "");
        assert!(quest_completed(&world, player, Q454));
        let prizes = (15660..=15811)
            .map(|item| item_count(&world, player, item))
            .sum::<i64>();
        assert!(prizes == 1 || prizes == 3, "{prizes}");
    }
}

/// Every prize of Java's lists comes up, the second of each as often as the
/// rest. F209.
#[test]
fn q454_the_second_prize_is_not_rare() {
    let (mut world, soldier, _rxs) = by_the_soldier(1);
    let ermian = beside(&mut world, ERMIAN);
    let mut second = 0;
    // Group, chance, recipe or pieces: each chance once, heavy recipes.
    for chance in 0..100 {
        new_run(&mut world, soldier, chance > 0);
        world.force_rolls([0, chance, 0]);
        press(&mut world, PLAYER, ermian, "");
        assert!(quest_completed(&world, PLAYER, Q454));
        second = item_count(&world, PLAYER, 15798);
    }
    assert_eq!(second, 11, "F209");
    assert_eq!(item_count(&world, PLAYER, 15792), 11);
    assert_eq!(item_count(&world, PLAYER, 15811), 12);
}

/// The quest at its end, on a new day after the first.
fn new_run(world: &mut World, soldier: i32, again: bool) {
    if again {
        new_day(world, Q454);
    }
    take_up(world, PLAYER, soldier);
    let script = world.quests.by_name(Q454).unwrap().clone();
    game_loop::quests::QuestCtx::outside_event(world, 1, PLAYER, script).set_memo_state(4);
}

/// Left behind for three checks, he gives up, and Ermian has only thanks.
#[test]
fn q454_the_soldier_is_lost() {
    let (mut world, soldier, mut rxs) = by_the_soldier(1);
    take_up(&mut world, PLAYER, soldier);
    press(&mut world, PLAYER, soldier, "agree2");
    let (x, y, z) = at(&world, PLAYER);
    // Through one of the seed's teleports he comes along.
    game_loop::death::teleport_player(&mut world, PLAYER, x + 6000, y, z);
    seconds(&mut world, 3);
    assert_eq!(
        at(&world, soldier).0,
        at(&world, PLAYER).0,
        "through after the leader"
    );
    game_loop::death::teleport_player(&mut world, PLAYER, x, y + 10_000, z);
    drain(&mut rxs[0]);
    seconds(&mut world, 7);
    let out = drain(&mut rxs[0]);
    assert!(
        [1_801_174, 1_801_175, 1_801_176]
            .iter()
            .all(|l| says(&out, *l))
    );
    commons::assert_empty!(npcs_of(&mut world, SOLDIER));
    assert_eq!(memo(&world, PLAYER), 3);
    let ermian = beside(&mut world, ERMIAN);
    press(&mut world, PLAYER, ermian, "");
    assert!(quest_completed(&world, PLAYER, Q454));
}

/// Eleven minutes are all he has; a second party member's "Agree" does not
/// start them again. F209.
#[test]
fn q454_the_soldier_runs_out_of_time() {
    let (mut world, soldier, _rxs) = by_the_soldier(2);
    make_party(&mut world, &[PLAYER, PLAYER + 1], LootRule::FindersKeepers);
    take_up(&mut world, PLAYER, soldier);
    take_up(&mut world, PLAYER + 1, soldier);
    press(&mut world, PLAYER, soldier, "agree1");
    seconds(&mut world, 50);
    press(&mut world, PLAYER + 1, soldier, "agree1");
    assert_eq!(memo(&world, PLAYER + 1), 2);
    seconds(&mut world, 605);
    assert_eq!(npcs_of(&mut world, SOLDIER).len(), 1);
    seconds(&mut world, 10);
    commons::assert_empty!(npcs_of(&mut world, SOLDIER));
    assert_eq!((memo(&world, PLAYER), memo(&world, PLAYER + 1)), (3, 3));
}

/// A soldier whose leader is gone is anyone's again; one on his way gives
/// up, and those left with the quest are not stuck with it. F209.
#[test]
fn q454_the_leader_leaves() {
    let (mut world, soldier, _rxs) = by_the_soldier(3);
    take_up(&mut world, PLAYER + 2, soldier);
    despawn(&mut world, PLAYER + 2);
    take_up(&mut world, PLAYER, soldier);
    assert_eq!(memo(&world, PLAYER), 1, "F209: free again");
    make_party(&mut world, &[PLAYER, PLAYER + 1], LootRule::FindersKeepers);
    take_up(&mut world, PLAYER + 1, soldier);
    press(&mut world, PLAYER, soldier, "agree2");
    assert_eq!(memo(&world, PLAYER + 1), 2);
    despawn(&mut world, PLAYER);
    seconds(&mut world, 3);
    commons::assert_empty!(npcs_of(&mut world, SOLDIER));
    let (x, y, z) = at(&world, PLAYER + 1);
    let ermian = game_loop::npc::spawn::spawn_npc_at(&mut world, ERMIAN, x + 30, y, z, 0).unwrap();
    press(&mut world, PLAYER + 1, ermian, "");
    assert!(quest_completed(&world, PLAYER + 1, Q454), "F209: not stuck");
}

fn despawn(world: &mut World, player: i32) {
    let client = game_loop::helpers::client_for_player(world, player).unwrap();
    game_loop::net::on_disconnect(world, client);
}

/// Q454: an auto-attack blow on the soldier calms him (script value 1) and
/// he gasps two seconds later; a skill's hit is not `ON_CREATURE_ATTACKED`.
#[test]
fn q454_a_struck_soldier_gasps() {
    const GASP: i32 = 1_620_046;
    let (mut world, mut rx) = ti_world(84);
    let soldier = beside(&mut world, SOLDIER);
    let script_value = |world: &World| world.comp::<model::npc::Npc>(soldier).script_value;
    combat::npc_receive_damage(&mut world, soldier, PLAYER, 10.0, combat::DamageHit::SKILL);
    assert_eq!(script_value(&world), 0, "a skill is not an attack");
    drain(&mut rx);
    combat::npc_receive_damage(
        &mut world,
        soldier,
        PLAYER,
        10.0,
        combat::DamageHit::default(),
    );
    assert_eq!(script_value(&world), 1);
    assert!(!says(&drain(&mut rx), GASP), "not yet");
    seconds(&mut world, 3);
    assert!(says(&drain(&mut rx), GASP));
}
