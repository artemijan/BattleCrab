//! The Seed of Hellfire's first quests (10381–10384) and the Temple of Tauti.

use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::testutils::story::{
    PLAYER, RAID, appear, casts, complete, give_quest, kill_until, npc_here, open_chat, raid,
    strike, talk_page, ti_world,
};
use commons::number::ToNumber;

const SCRIPT: &str = "TautiWarzone";
const KEUCEREUS: i32 = 32548;
const KBALDIR: i32 = 32733;
const SIZRAK: i32 = 33669;
const AKU: i32 = 33671;
const FERGASON: i32 = 33681;
const DEVICE: i32 = 33678;
const KEY: i32 = 34899;
const Q10381: &str = "Q10381_ToTheSeedOfHellfire";
const Q10382: &str = "Q10382_DayOfLiberation";
const Q10383: &str = "Q10383_FergasonsOffer";
const Q10384: &str = "Q10384_AnAudienceWithTauti";

/// A mark from everyone, and the level of the temple in question.
fn enter_temple(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    sizrak: i32,
    button: &str,
    mark: i32,
    [low, enough]: [i32; 2],
) {
    let last = RAID[13];
    for (i, &member) in RAID.iter().enumerate().take(13) {
        give_item(world, member, 991_000 + i.to_i32(), mark, 2);
    }
    // The other temple's mark does not do.
    give_item(world, last, 991_100, 34909 + 34910 - mark, 1);
    set_level(world, last, low);
    drain(rx);
    event(world, sizrak, SCRIPT, button);
    assert!(any_html(rx).contains(&format!("under level {enough}")));
    set_level(world, last, enough);
    event(world, sizrak, SCRIPT, button);
    assert_eq!(instance_of(world, PLAYER), 0, "one has no mark");
    assert_eq!(item_count(world, PLAYER, mark), 2);
    give_item(world, last, 991_101, mark, 1);
    event(world, sizrak, SCRIPT, button);
    assert_eq!(item_count(world, PLAYER, mark), 1);
    assert_eq!(item_count(world, last, mark), 0);
}

/// Through the hall and Zahak's guard, up to Tauti with the axe; returns him.
fn storm(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    id: i32,
    bosses: [i32; 2],
) -> i32 {
    let device = alive(world, id, DEVICE)[0];
    give_item(world, PLAYER, 990_001, KEY, 1);
    pass(world, 6);
    assert_eq!(world.instances.status(id), 1);
    assert_eq!(item_count(world, PLAYER, KEY), 0, "no key from last time");
    event(world, device, SCRIPT, "teleport");
    event(world, device, SCRIPT, "useKey");
    assert_eq!(world.instances.status(id), 1);
    for kunda in [19262, 19263, 19264] {
        assert_eq!(world.instances.status(id), 1);
        for oid in alive(world, id, kunda) {
            npc_do_die(world, oid, PLAYER);
        }
    }
    pass(world, 6);
    assert_eq!(world.instances.status(id), 2);
    assert!(!alive(world, id, 33680).is_empty(), "F226: allies may live");

    let at = |world: &mut World, spot: (i32, i32, i32)| {
        game_loop::space::position::set_position(world, PLAYER, spot);
    };
    at(world, (-147_682, 174_400, -10872));
    drain(rx);
    open_chat(world, device);
    assert!(any_html(rx).contains("need a key"));
    let zahak = alive(world, id, 19266)[0];
    npc_do_die(world, zahak, PLAYER);
    assert_eq!(ground_items_of(world, KEY).len(), 1);
    give_item(world, PLAYER, 990_002, KEY, 1);
    open_chat(world, device);
    assert!(any_html(rx).contains("useKey"));
    event(world, device, SCRIPT, "useKey");
    assert_eq!(item_count(world, PLAYER, KEY), 0);
    event(world, device, SCRIPT, "teleport");
    appear(world);
    for member in RAID {
        let p = game_loop::space::position::pos_of(world, member).unwrap();
        assert_eq!((p.0, p.1), (-148_972, 209_879));
    }
    assert!(door_open(world, id, 15_240_002));
    // F226: one who comes back goes up alone, and calls no second Tauti.
    at(world, (-147_682, 174_400, -10872));
    game_loop::space::position::set_position(world, RAID[1], (-147_700, 174_400, -10872));
    event(world, device, SCRIPT, "teleport");
    game_loop::death::handle_appearing(world, 1);
    let left = game_loop::space::position::pos_of(world, RAID[1]).unwrap();
    assert_eq!(left.1, 174_400);
    game_loop::space::position::set_position(world, RAID[1], (-148_972, 209_879, -10199));
    commons::assert_empty!(alive(world, id, bosses[0]));
    pass(world, 61);
    let tauti = alive(world, id, bosses[0]);
    assert_eq!(tauti.len(), 1);
    assert!(door_open(world, id, 15_240_001));

    let tauti = tauti[0];
    strike(world, tauti, 0.9);
    assert_eq!(world.instances.status(id), 5);
    assert!(!door_open(world, id, 15_240_001) && !door_open(world, id, 15_240_002));
    strike(world, tauti, 0.2);
    assert_eq!(world.instances.status(id), 5);
    let cast = casts(world, tauti, Some(100), 60);
    let set = [15042, 15044, 15046, 15047, 15048, 15050];
    assert!(
        cast.len() >= 3 && cast.iter().all(|s| set.contains(s)),
        "{cast:?}"
    );
    strike(world, tauti, 0.14);
    assert_eq!(world.instances.status(id), 6);
    commons::assert_empty!(alive(world, id, bosses[0]));
    pass(world, 16);
    let axe = alive(world, id, bosses[1]);
    assert_eq!(axe.len(), 1);
    let p = game_loop::space::position::pos_of(world, axe[0]).unwrap();
    for member in RAID {
        game_loop::space::position::set_position(world, member, p);
    }
    combat::npc_receive_damage(world, axe[0], PLAYER, 1.0, combat::DamageHit::SKILL);
    for (off, set) in [(100, [15165, 15167, 15169]), (900, [15163, 15168, 15169])] {
        let cast = casts(world, axe[0], Some(off), 60);
        assert!(
            cast.len() >= 3 && cast.iter().all(|s| set.contains(s)),
            "the raid {off} off: {cast:?}"
        );
    }
    assert_eq!(
        game_loop::space::position::pos_of(world, axe[0]),
        Some(p),
        "he stays"
    );
    for member in RAID {
        game_loop::space::position::set_position(world, member, p);
    }
    axe[0]
}

/// The player speaks to `npc` about 10381 and presses `button`: it leads to a
/// page that offers `next` (F226).
#[track_caller]
fn assert_button_offers(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
    button: &str,
    next: &str,
) {
    talk(world, npc, Q10381);
    drain(rx);
    event(world, npc, Q10381, button);
    assert!(any_html(rx).contains(next), "F226: {button}");
}

#[test]
fn q10381_to_the_seed_of_hellfire() {
    let (mut world, mut rx) = ti_world(97);
    let [keucereus, kbaldir, sizrak] =
        [KEUCEREUS, KBALDIR, SIZRAK].map(|n| npc_here(&mut world, n));
    talk(&mut world, keucereus, Q10381);
    drain(&mut rx);
    event(&mut world, keucereus, Q10381, "32548-03.html");
    assert!(any_html(&mut rx).contains("Hurry to him"));
    event(&mut world, sizrak, Q10381, "33669-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10381), Some(1));
    let [button, next] = ["32733-02.html", "32733-03.html"];
    assert_button_offers(&mut world, &mut rx, kbaldir, button, next);
    event(&mut world, kbaldir, Q10381, "32733-03.html");
    event(&mut world, kbaldir, Q10381, "32733-03.html");
    assert_eq!(item_count(&world, PLAYER, 34957), 1);
    let [button, next] = ["33669-02.html", "33669-03.html"];
    assert_button_offers(&mut world, &mut rx, sizrak, button, next);
    event(&mut world, sizrak, Q10381, "33669-03.html");
    assert!(quest_completed(&world, PLAYER, Q10381));
    assert_eq!(item_count(&world, PLAYER, 34957), 0);
}

/// The southern Zofan have petras too, and Aku pays for twenty.
#[test]
fn q10383_fergasons_offer() {
    let (mut world, mut rx) = ti_world(97);
    let [sizrak, aku, fergason] = [SIZRAK, AKU, FERGASON].map(|n| npc_here(&mut world, n));
    assert!(talk_page(&mut world, &mut rx, sizrak, Q10383).contains("prerequisite"));
    complete(&mut world, Q10381);
    talk(&mut world, sizrak, Q10383);
    event(&mut world, sizrak, Q10383, "sofa_sizraku_q10383_03.html");
    event(&mut world, aku, Q10383, "sofa_aku_q10383_03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10383), Some(1));
    event(
        &mut world,
        fergason,
        Q10383,
        "maestro_ferguson_q10383_04.html",
    );
    assert!(talk_page(&mut world, &mut rx, aku, Q10383).contains("not enough"));
    give_item(&mut world, PLAYER, 990_001, 34958, 19);
    kill_until(&mut world, Q10383, 23229, 2);
    event(
        &mut world,
        fergason,
        Q10383,
        "maestro_ferguson_q10383_04.html",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10383), Some(3));
    event(&mut world, aku, Q10383, "sofa_aku_q10383_03.html");
    assert!(quest_completed(&world, PLAYER, Q10383));
    assert_eq!(item_count(&world, PLAYER, 34958), 0);
}

#[test]
fn the_common_temple_and_q10382() {
    let (mut world, mut rx, sizrak) = raid();
    complete(&mut world, Q10381);
    talk(&mut world, sizrak, Q10382);
    event(&mut world, sizrak, Q10382, "sofa_sizraku_q10382_03.html");
    event(&mut world, sizrak, Q10382, "sofa_sizraku_q10382_10.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10382), Some(1));
    give_quest(&mut world, RAID[13], Q10382, "1");

    enter_temple(
        &mut world,
        &mut rx,
        sizrak,
        "enterEasyInstance",
        34909,
        [94, 95],
    );
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    appear(&mut world);
    for member in RAID {
        assert_eq!(instance_of(&world, member), id);
    }
    let tauti = storm(&mut world, &mut rx, id, [29233, 29236]);
    npc_do_die(&mut world, tauti, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10382), Some(2));
    assert_eq!(quest_cond(&world, RAID[13], Q10382), Some(2), "F226");
    let now = world.now_millis();
    assert!(world.instances.instance_time(PLAYER, 218, now).0.is_some());
    pass(&mut world, 301);
    assert!(world.instances.get(id).is_none());

    let sizrak = npc_here(&mut world, SIZRAK);
    talk(&mut world, sizrak, Q10382);
    event(&mut world, sizrak, Q10382, "sofa_sizraku_q10382_10.html");
    assert!(quest_completed(&world, PLAYER, Q10382));
    assert_eq!(item_count(&world, PLAYER, 35293), 1);
}

#[test]
fn the_extreme_temple_and_q10384() {
    let (mut world, mut rx, sizrak) = raid();
    complete(&mut world, Q10383);
    let [fergason, aku] = [FERGASON, AKU].map(|n| npc_here(&mut world, n));
    talk(&mut world, fergason, Q10384);
    event(
        &mut world,
        fergason,
        Q10384,
        "maestro_ferguson_q10384_04.html",
    );
    event(
        &mut world,
        fergason,
        Q10384,
        "maestro_ferguson_q10384_11.html",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10384), Some(1));
    event(&mut world, aku, Q10384, "sofa_aku_q10384_02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10384), Some(2));
    give_quest(&mut world, RAID[8], Q10384, "2");

    enter_temple(
        &mut world,
        &mut rx,
        sizrak,
        "enterExtremeInstance",
        34910,
        [96, 97],
    );
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    appear(&mut world);
    let tauti = storm(&mut world, &mut rx, id, [29234, 29237]);
    npc_do_die(&mut world, tauti, PLAYER);
    assert_eq!(item_count(&world, PLAYER, 34960), 1);
    assert_eq!(item_count(&world, RAID[8], 34960), 1, "F226");
    game_loop::space::instances::exit(&mut world, PLAYER);
    game_loop::death::handle_appearing(&mut world, 1);
    event(&mut world, aku, Q10384, "sofa_aku_q10384_02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10384), Some(3));
    let fergason = npc_here(&mut world, FERGASON);
    event(
        &mut world,
        fergason,
        Q10384,
        "maestro_ferguson_q10384_11.html",
    );
    assert!(quest_completed(&world, PLAYER, Q10384));
    assert_eq!(item_count(&world, PLAYER, 35295), 1);
}
