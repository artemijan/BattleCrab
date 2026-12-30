//! Relic Exploration (183) and the Nikola/Lorain series after it (184–191),
//! with the Giant's alarm in Cruma Tower.

use super::*;
use crate::game_loop::testutils::story::{PLAYER, complete, kill, npc_here, ti_world};

const Q183: &str = "Q00183_RelicExploration";
const Q184: &str = "Q00184_ArtOfPersuasion";
const Q185: &str = "Q00185_NikolasCooperation";
const Q186: &str = "Q00186_ContractExecution";
const Q187: &str = "Q00187_NikolasHeart";
const Q188: &str = "Q00188_SealRemoval";
const Q189: &str = "Q00189_ContractCompletion";
const Q190: &str = "Q00190_LostDream";
const Q191: &str = "Q00191_VainConclusion";

const KUSTO: i32 = 30512;
const NIKOLA: i32 = 30621;
const LORAIN: i32 = 30673;
const DEVICE: i32 = 32366;
const ALARM: i32 = 32367;
const LUKA: i32 = 31437;
const SHEGFIELD: i32 = 30068;
const DOROTHY: i32 = 30970;
const JURIS: i32 = 30113;
const CERTIFICATE: i32 = 10362;

struct Npcs {
    kusto: i32,
    nikola: i32,
    lorain: i32,
    device: i32,
}

fn place_npcs(world: &mut World) -> Npcs {
    Npcs {
        kusto: npc_here(world, KUSTO),
        nikola: npc_here(world, NIKOLA),
        lorain: npc_here(world, LORAIN),
        device: npc_here(world, DEVICE),
    }
}

fn world_after_183(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>, Npcs) {
    let (mut world, mut rx) = ti_world(level);
    let n = place_npcs(&mut world);
    talk(&mut world, n.kusto, Q183);
    event(&mut world, n.kusto, Q183, "30512-04.htm");
    event(&mut world, n.lorain, Q183, "30673-04.html");
    event(&mut world, n.nikola, Q183, "30621-02.html");
    assert!(quest_completed(&world, PLAYER, Q183));
    // `set_level` leaves the exp at 0, so the reward re-levelled the player.
    set_level(&mut world, PLAYER, level);
    drain(&mut rx);
    (world, rx, n)
}

fn memo(world: &World, quest: &str) -> i32 {
    quest_var_int(world, PLAYER, quest, model::quest::MEMO_VAR)
}

/// Those of 183 and what follows it, for one who has just done `quest`.
fn world_after(level: i32, quest: &str) -> (World, UnboundedReceiver<bytes::Bytes>, Npcs) {
    let (mut world, rx) = ti_world(level);
    let n = place_npcs(&mut world);
    complete(&mut world, quest);
    (world, rx, n)
}

/// Lorain, then the device sets off the alarm.
fn to_the_alarm(world: &mut World, n: &Npcs, quest: &str) -> i32 {
    talk(world, n.nikola, quest);
    event(world, n.nikola, quest, "30621-06.htm");
    assert_eq!(quest_cond(world, PLAYER, quest), Some(1), "{quest} started");
    event(world, n.lorain, quest, "30673-03.html");
    event(world, n.lorain, quest, "30673-05.html");
    assert_eq!(memo(world, quest), 3);
    event(world, n.device, quest, "32366-03.html");
    let alarms = world.npcs_by_id.get(&ALARM).cloned().unwrap_or_default();
    assert_eq!(alarms.len(), 1, "the alarm goes off");
    alarms[0]
}

/// 183's "Contract" opens 184; 185 is then closed (F175). The passcode
/// (three right answers) gives the metallograph and the certificate.
#[test]
fn q184_the_contract() {
    let (mut world, mut rx, n) = world_after_183(40);
    event(&mut world, n.nikola, Q183, "Contract");
    assert!(any_html(&mut rx).contains("Q00184_ArtOfPersuasion 30621-04.htm"));
    let alarm = to_the_alarm(&mut world, &n, Q184);
    talk(&mut world, n.nikola, Q185);
    event(&mut world, n.nikola, Q185, "30621-06.htm");
    assert_ne!(
        quest_cond(&world, PLAYER, Q185),
        Some(1),
        "F175: one or the other"
    );

    for answer in ["2", "3", "4", "5", "6"] {
        event(&mut world, alarm, "Alarm", answer);
    }
    assert_eq!(memo(&world, Q184), 4, "the passcode is right");
    assert!(world.npcs_by_id.get(&ALARM).is_none_or(Vec::is_empty));
    event(&mut world, n.device, Q184, "32366-06.html");
    assert_eq!(item_count(&world, PLAYER, 10359), 1, "the metallograph");
    event(&mut world, n.lorain, Q184, "30673-09.html");
    assert!(quest_completed(&world, PLAYER, Q184));
    assert_eq!(item_count(&world, PLAYER, CERTIFICATE), 1);
}

/// Level 41 and the certificate, which Lorain takes.
#[test]
fn q186_contract_execution() {
    let (mut world, _rx, n) = world_after(41, Q184);
    give_item(&mut world, PLAYER, 990_001, CERTIFICATE, 1);
    talk(&mut world, n.lorain, Q186);
    event(&mut world, n.lorain, Q186, "30673-03.htm");
    assert_eq!(item_count(&world, PLAYER, CERTIFICATE), 0);
    event(&mut world, n.nikola, Q186, "30621-03.html");
    kill(&mut world, 20582);
    assert_eq!(item_count(&world, PLAYER, 10367), 1, "the accessory");
    let luka = npc_here(&mut world, LUKA);
    event(&mut world, luka, Q186, "31437-04.html");
    event(&mut world, luka, Q186, "31437-06.html");
    assert!(quest_completed(&world, PLAYER, Q186));
}

#[test]
fn q189_contract_completion() {
    let (mut world, _rx, n) = world_after(42, Q186);
    let luka = npc_here(&mut world, LUKA);
    let shegfield = npc_here(&mut world, SHEGFIELD);
    talk(&mut world, luka, Q189);
    event(&mut world, luka, Q189, "31437-03.htm");
    event(&mut world, n.lorain, Q189, "30673-02.html");
    event(&mut world, shegfield, Q189, "30068-03.html");
    talk(&mut world, n.lorain, Q189);
    event(&mut world, n.kusto, Q189, "30512-02.html");
    assert!(quest_completed(&world, PLAYER, Q189));
}

/// 188 without the certificate, then 191. F176: no crafted starts.
#[test]
fn q188_seal_removal_and_q191_vain_conclusion() {
    let (mut world, _rx, n) = world_after(42, Q184);
    let shegfield = npc_here(&mut world, SHEGFIELD);
    let dorothy = npc_here(&mut world, DOROTHY);
    talk(&mut world, dorothy, Q191);
    event(&mut world, dorothy, Q191, "30970-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q191), Some(1), "F176: 188 first");
    talk(&mut world, n.lorain, Q188);
    event(&mut world, n.lorain, Q188, "30673-03.htm");
    event(&mut world, n.nikola, Q188, "30621-03.html");
    event(&mut world, dorothy, Q188, "30970-03.html");
    assert!(quest_completed(&world, PLAYER, Q188));
    set_level(&mut world, PLAYER, 42);
    event(&mut world, dorothy, Q191, "30970-04.htm");
    event(&mut world, n.lorain, Q191, "30673-02.html");
    event(&mut world, shegfield, Q191, "30068-03.html");
    talk(&mut world, n.lorain, Q191);
    event(&mut world, n.kusto, Q191, "30512-02.html");
    assert!(quest_completed(&world, PLAYER, Q191));
}

/// Left alone, the alarm crushes the recorder after two minutes: 185 moves
/// to the broken pieces and Lorain pays without the certificate, so 187 is
/// not offered. The passcode earns it.
#[test]
fn q185_nikolas_cooperation() {
    let (mut world, _rx, n) = world_after_183(40);
    to_the_alarm(&mut world, &n, Q185);
    advance_ticks(&mut world, 1210);
    assert_eq!(memo(&world, Q185), 5, "recorder crushed");
    assert!(world.npcs_by_id.get(&ALARM).is_none_or(Vec::is_empty));
    event(&mut world, n.device, Q185, "32366-08.html");
    event(&mut world, n.lorain, Q185, "30673-09.html");
    assert!(quest_completed(&world, PLAYER, Q185));
    assert_eq!(item_count(&world, PLAYER, CERTIFICATE), 0);
    set_level(&mut world, PLAYER, 41);
    talk(&mut world, n.lorain, Q187);
    event(&mut world, n.lorain, Q187, "30673-03.htm");
    assert_ne!(
        quest_cond(&world, PLAYER, Q187),
        Some(1),
        "F176: no certificate"
    );

    let (mut world, _rx, n) = world_after_183(40);
    let alarm = to_the_alarm(&mut world, &n, Q185);
    for answer in ["2", "3", "4", "5", "6"] {
        event(&mut world, alarm, "Alarm", answer);
    }
    event(&mut world, n.device, Q185, "32366-06.html");
    event(&mut world, n.lorain, Q185, "30673-09.html");
    assert_eq!(item_count(&world, PLAYER, CERTIFICATE), 1);
}

#[test]
fn q187_nikolas_heart() {
    let (mut world, _rx, n) = world_after(41, Q185);
    give_item(&mut world, PLAYER, 990_001, CERTIFICATE, 1);
    talk(&mut world, n.lorain, Q187);
    event(&mut world, n.lorain, Q187, "30673-03.htm");
    event(&mut world, n.nikola, Q187, "30621-03.html");
    event(&mut world, n.kusto, Q187, "30512-03.html");
    assert!(quest_completed(&world, PLAYER, Q187));
}

#[test]
fn q190_lost_dream() {
    let (mut world, _rx, n) = world_after(42, Q187);
    let juris = npc_here(&mut world, JURIS);
    talk(&mut world, n.kusto, Q190);
    event(&mut world, n.kusto, Q190, "30512-03.htm");
    event(&mut world, juris, Q190, "30113-03.html");
    event(&mut world, n.kusto, Q190, "30512-06.html");
    talk(&mut world, n.lorain, Q190);
    talk(&mut world, n.nikola, Q190);
    talk(&mut world, n.kusto, Q190);
    assert!(quest_completed(&world, PLAYER, Q190));
}

/// A wrong passcode starts over; and only the owner can answer (F175).
#[test]
fn the_alarm_answers_only_its_owner() {
    const OTHER: i32 = 7402;
    let (mut world, _rx, n) = world_after_183(40);
    let alarm = to_the_alarm(&mut world, &n, Q184);
    event(&mut world, alarm, "Alarm", "3");
    event(&mut world, alarm, "Alarm", "6");
    assert_eq!(memo(&world, Q184), 3, "two short: start over");

    let (x, y, z) = crate::game_loop::space::position::pos_of(&world, PLAYER).unwrap();
    let _orx = ingame_player(&mut world, 2, OTHER, x, y, z);
    set_level(&mut world, OTHER, 40);
    let mut quests = world
        .comp::<model::components::social::Quests>(PLAYER)
        .clone();
    quests.0.retain(|k, _| k == Q184);
    world.objects.add_components(&OTHER, quests);
    for answer in ["3", "4", "5", "6"] {
        bypass(&mut world, 2, &format!("npc_{alarm}_Script Alarm {answer}"));
    }
    let other_memo = world
        .objects
        .get_component::<model::components::social::Quests>(&OTHER)
        .and_then(|q| {
            q.0.get(Q184)
                .and_then(|qs| qs.vars.get(model::quest::MEMO_VAR).cloned())
        });
    assert_eq!(other_memo.as_deref(), Some("3"), "not their alarm");
    assert_eq!(world.npcs_by_id.get(&ALARM).map(Vec::len), Some(1));
}
