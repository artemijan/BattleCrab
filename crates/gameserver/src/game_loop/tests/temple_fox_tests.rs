//! Temple Champion (137, 138) and Shadow Fox (139–141): Sylvain's two
//! quests in Giran, then Mia, Kluck and Natools.

use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::*;
use crate::game_loop::space::position::pos_of;

const Q137: &str = "Q00137_TempleChampionPart1";
const Q138: &str = "Q00138_TempleChampionPart2";
const Q139: &str = "Q00139_ShadowFoxPart1";
const Q140: &str = "Q00140_ShadowFoxPart2";
const Q141: &str = "Q00141_ShadowFoxPart3";

const SYLVAIN: i32 = 30070;
const MIA: i32 = 30896;
const KLUCK: i32 = 30895;
const XENOVIA: i32 = 30912;
const NATOOLS: i32 = 30894;

/// Kills `npc_id` until the player holds `count` of `item_id`.
fn hunt(world: &mut World, npc_id: i32, item_id: i32, count: i64) {
    for _ in 0..500 {
        if item_count(world, PLAYER, item_id) >= count {
            return;
        }
        kill(world, npc_id);
    }
    panic!("500 kills of {npc_id} did not give {count} of {item_id}");
}

/// 137 waits for 134 and 135; thirty fragments, then the two badges pay.
#[test]
fn q137_temple_champion_part1() {
    let (mut world, _rx) = ti_world(35);
    let sylvain = npc_here(&mut world, SYLVAIN);
    talk(&mut world, sylvain, Q137);
    event(&mut world, sylvain, Q137, "30070-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q137), None, "134 and 135 first");

    complete(&mut world, "Q00134_TempleMissionary");
    complete(&mut world, "Q00135_TempleExecutor");
    talk(&mut world, sylvain, Q137);
    event(&mut world, sylvain, Q137, "30070-02.htm");
    event(&mut world, sylvain, Q137, "30070-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q137), Some(2));
    for _ in 0..30 {
        kill(&mut world, 20055);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q137), Some(3));
    talk(&mut world, sylvain, Q137);
    assert_eq!(item_count(&world, PLAYER, 10340), 0, "fragments handed in");
    event(&mut world, sylvain, Q137, "30070-16.html");
    assert!(!quest_completed(&world, PLAYER, Q137), "no badges yet");
    give_item(&mut world, PLAYER, 990_301, 10334, 1);
    give_item(&mut world, PLAYER, 990_302, 10339, 1);
    event(&mut world, sylvain, Q137, "30070-16.html");
    assert!(quest_completed(&world, PLAYER, Q137));
    assert_eq!(item_count(&world, PLAYER, 10334), 0);
}

/// Round 5: Sylvain's talk buttons set the step only at cond 1, and his pay
/// waits for the fragments to be handed in.
#[test]
fn q137_pay_waits_for_the_fragments() {
    let (mut world, _rx) = ti_world(35);
    complete(&mut world, "Q00134_TempleMissionary");
    complete(&mut world, "Q00135_TempleExecutor");
    let sylvain = npc_here(&mut world, SYLVAIN);
    talk(&mut world, sylvain, Q137);
    event(&mut world, sylvain, Q137, "30070-02.htm");
    event(&mut world, sylvain, Q137, "30070-08.html");
    for _ in 0..30 {
        kill(&mut world, 20055);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q137), Some(3));
    give_item(&mut world, PLAYER, 990_303, 10334, 1);
    give_item(&mut world, PLAYER, 990_304, 10339, 1);
    event(&mut world, sylvain, Q137, "30070-05.html");
    event(&mut world, sylvain, Q137, "30070-16.html");
    assert!(
        !quest_completed(&world, PLAYER, Q137),
        "fragments not handed in"
    );
    talk(&mut world, sylvain, Q137);
    assert_eq!(item_count(&world, PLAYER, 10340), 0, "handed in now");
    event(&mut world, sylvain, Q137, "30070-16.html");
    assert!(quest_completed(&world, PLAYER, Q137));
}

/// Round 5: once the message is taken, the angel has no more to say about
/// the quest (Java's no-quest page).
#[test]
fn q143_angel_is_silent_after_the_message() {
    const Q143: &str = "Q00143_FallenAngelRequestOfDusk";
    let (mut world, mut rx) = ti_world(40);
    let angel = npc_here(&mut world, 32369);
    super::tauti_tests::give_quest(&mut world, PLAYER, Q143, "3");
    drain(&mut rx);
    talk(&mut world, angel, Q143);
    assert!(any_html(&mut rx).contains("The angel looks lost"));
    super::tauti_tests::give_quest(&mut world, PLAYER, Q143, "5");
    talk(&mut world, angel, Q143);
    let page = any_html(&mut rx);
    assert!(!page.is_empty());
    assert!(!page.contains("The angel looks lost"), "{page}");
}

/// 138 round Pupina, Angus and Sla. F170: Sylvain pays only at cond 7.
#[test]
fn q138_temple_champion_part2() {
    let (mut world, _rx) = ti_world(36);
    complete(&mut world, Q137);
    let sylvain = npc_here(&mut world, SYLVAIN);
    let pupina = npc_here(&mut world, 30118);
    let angus = npc_here(&mut world, 30474);
    let sla = npc_here(&mut world, 30666);
    talk(&mut world, sylvain, Q138);
    event(&mut world, sylvain, Q138, "30070-02.htm");
    assert_eq!(item_count(&world, PLAYER, 10341), 1, "the manifesto");
    event(&mut world, sylvain, Q138, "30070-05.html");
    assert!(!quest_completed(&world, PLAYER, Q138), "F170");
    event(&mut world, sylvain, Q138, "30070-03.html");
    event(&mut world, pupina, Q138, "30118-06.html");
    event(&mut world, angus, Q138, "30474-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q138), Some(4));
    for _ in 0..10 {
        kill(&mut world, 20176);
    }
    talk(&mut world, angus, Q138);
    assert_eq!(quest_cond(&world, PLAYER, Q138), Some(5));
    talk(&mut world, pupina, Q138);
    event(&mut world, pupina, Q138, "30118-09.html");
    event(&mut world, sla, Q138, "30666-02.html");
    event(&mut world, sla, Q138, "30666-03.html");
    event(&mut world, sla, Q138, "30666-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q138), Some(7));
    event(&mut world, sylvain, Q138, "30070-05.html");
    assert!(quest_completed(&world, PLAYER, Q138));
}

/// Mia's chest. F169: a party kill's drop goes to the member on the quest,
/// not the killer. F170: the reward waits for an opened chest.
#[test]
fn q139_shadow_fox_part1() {
    const MEMBER: i32 = 7402;
    let (mut world, _rx) = ti_world(37);
    let (x, y, z) = pos_of(&world, PLAYER).unwrap();
    let _mrx = ingame_player(&mut world, 2, MEMBER, x, y, z);
    set_level(&mut world, MEMBER, 37);
    for oid in [PLAYER, MEMBER] {
        world
            .objects
            .get_component_mut::<model::components::social::Quests>(&oid)
            .unwrap()
            .0
            .entry(Q138.to_string())
            .or_default()
            .state = model::quest::state::COMPLETED;
    }
    // The member takes the quest through to the hunt.
    let mia = npc_here(&mut world, MIA);
    let bypass = |world: &mut World, ev: &str| {
        handle_request_bypass_to_server(
            world,
            2,
            &bypass_body(&format!("npc_{mia}_Script {Q139} {ev}")),
        );
    };
    handle_request_bypass_to_server(
        &mut world,
        2,
        &bypass_body(&format!("npc_{mia}_Script {Q139}")),
    );
    bypass(&mut world, "30896-04.htm");
    bypass(&mut world, "30896-19.html");
    assert!(!quest_completed(&world, MEMBER, Q139), "F170");
    // Round 22: -13 takes only its own step, after -11's talk.
    bypass(&mut world, "30896-11.html");
    bypass(&mut world, "30896-13.html");
    assert_eq!(quest_cond(&world, MEMBER, Q139), Some(2));

    make_party(&mut world, &[PLAYER, MEMBER], LootRule::FindersKeepers);
    for _ in 0..40 {
        kill(&mut world, 20784);
    }
    let dropped = item_count(&world, MEMBER, 10345) + item_count(&world, MEMBER, 10346);
    assert!(dropped > 0, "the member gets the drops");
    assert_eq!(
        item_count(&world, PLAYER, 10345) + item_count(&world, PLAYER, 10346),
        0,
        "F169"
    );

    // Open the chest until it works (3 in 20 it breaks and eats one set).
    for _ in 0..50 {
        if quest_cond(&world, MEMBER, Q139) == Some(2)
            && world
                .objects
                .get_component::<model::components::social::Quests>(&MEMBER)
                .and_then(|q| q.0.get(Q139))
                .is_some_and(|qs| qs.vars.contains_key("talk"))
        {
            break;
        }
        give_item(&mut world, MEMBER, 990_401, 10345, 10);
        give_item(&mut world, MEMBER, 990_402, 10346, 1);
        bypass(&mut world, "30896-17.html");
    }
    bypass(&mut world, "30896-19.html");
    assert!(quest_completed(&world, MEMBER, Q139));
}

/// Kluck and Xenovia: crystals become oxyde until the cryptogram comes out.
#[test]
fn q140_shadow_fox_part2() {
    let (mut world, _rx) = ti_world(37);
    complete(&mut world, Q139);
    let kluck = npc_here(&mut world, KLUCK);
    let xenovia = npc_here(&mut world, XENOVIA);
    talk(&mut world, kluck, Q140);
    event(&mut world, kluck, Q140, "30895-03.htm");
    event(&mut world, kluck, Q140, "30895-07.html");
    event(&mut world, xenovia, Q140, "30912-06.html");
    event(&mut world, xenovia, Q140, "30912-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q140), Some(3));
    event(&mut world, xenovia, Q140, "30912-14.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q140),
        Some(3),
        "F170: no crystals"
    );
    for _ in 0..200 {
        if quest_cond(&world, PLAYER, Q140) == Some(4) {
            break;
        }
        hunt(&mut world, 20791, 10347, 5);
        event(&mut world, xenovia, Q140, "30912-14.html");
    }
    assert_eq!(quest_cond(&world, PLAYER, Q140), Some(4));
    event(&mut world, kluck, Q140, "30895-11.html");
    assert!(
        !quest_completed(&world, PLAYER, Q140),
        "F170: cryptogram first"
    );
    talk(&mut world, kluck, Q140);
    assert_eq!(item_count(&world, PLAYER, 10349), 0);
    event(&mut world, kluck, Q140, "30895-11.html");
    assert!(quest_completed(&world, PLAYER, Q140));
}

/// Natools's thirty reports. F170: the report button can't skip the hunt.
#[test]
fn q141_shadow_fox_part3() {
    let (mut world, _rx) = ti_world(37);
    complete(&mut world, Q140);
    let natools = npc_here(&mut world, NATOOLS);
    talk(&mut world, natools, Q141);
    event(&mut world, natools, Q141, "30894-03.htm");
    event(&mut world, natools, Q141, "30894-06.html");
    event(&mut world, natools, Q141, "30894-18.html");
    assert_eq!(quest_cond(&world, PLAYER, Q141), Some(2), "F170");
    for _ in 0..30 {
        kill(&mut world, 20791);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q141), Some(3));
    talk(&mut world, natools, Q141);
    assert_eq!(item_count(&world, PLAYER, 10350), 0);
    event(&mut world, natools, Q141, "30894-15.html");
    event(&mut world, natools, Q141, "30894-18.html");
    event(&mut world, natools, Q141, "30894-21.html");
    assert!(quest_completed(&world, PLAYER, Q141));
}

const Q134: &str = "Q00134_TempleMissionary";
const Q135: &str = "Q00135_TempleExecutor";

/// Glyvka and Rouke: fragments make tools, a tool draws out a traitor,
/// three reports earn the badge. F170: no badge before Rouke's report.
#[test]
fn q134_temple_missionary() {
    let (mut world, _rx) = ti_world(35);
    let glyvka = npc_here(&mut world, 30067);
    let rouke = npc_here(&mut world, 31418);
    talk(&mut world, glyvka, Q134);
    event(&mut world, glyvka, Q134, "30067-03.htm");
    event(&mut world, glyvka, Q134, "30067-10.html");
    assert!(!quest_completed(&world, PLAYER, Q134), "F170");
    event(&mut world, glyvka, Q134, "30067-06.html");
    event(&mut world, rouke, Q134, "31418-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q134), Some(3));
    hunt(&mut world, 20234, 10335, 30);
    talk(&mut world, rouke, Q134);
    assert_eq!(item_count(&world, PLAYER, 10336), 3, "three tools");
    for _ in 0..50 {
        if quest_cond(&world, PLAYER, Q134) == Some(4) {
            break;
        }
        if item_count(&world, PLAYER, 10336) == 0 {
            give_item(&mut world, PLAYER, 990_501, 10336, 1);
        }
        kill(&mut world, 20234);
        // The traitor a tool drew out.
        if let Some(&traitor) = world.npcs_by_id.get(&27339).and_then(|v| v.last()) {
            game_loop::npc::death::npc_do_die(&mut world, traitor, PLAYER);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q134), Some(4));
    talk(&mut world, rouke, Q134);
    event(&mut world, rouke, Q134, "31418-08.html");
    talk(&mut world, glyvka, Q134);
    event(&mut world, glyvka, Q134, "30067-10.html");
    assert!(quest_completed(&world, PLAYER, Q134));
    assert_eq!(item_count(&world, PLAYER, 10339), 1, "the badge");
}

/// Shegfield, Alex, then cargo for Sonin, crystals for Pano and maps for
/// Alex; Shegfield's badge.
#[test]
fn q135_temple_executor() {
    let (mut world, _rx) = ti_world(35);
    let shegfield = npc_here(&mut world, 30068);
    let alex = npc_here(&mut world, 30291);
    let pano = npc_here(&mut world, 30078);
    let sonin = npc_here(&mut world, 31773);
    talk(&mut world, shegfield, Q135);
    event(&mut world, shegfield, Q135, "30068-03.htm");
    talk(&mut world, shegfield, Q135);
    assert_eq!(quest_cond(&world, PLAYER, Q135), Some(2));
    talk(&mut world, alex, Q135);
    event(&mut world, alex, Q135, "30291-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q135), Some(3));
    for _ in 0..200 {
        if quest_cond(&world, PLAYER, Q135) == Some(4) {
            break;
        }
        kill(&mut world, 21107);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q135), Some(4));
    talk(&mut world, sonin, Q135);
    talk(&mut world, pano, Q135);
    talk(&mut world, alex, Q135);
    assert_eq!(quest_cond(&world, PLAYER, Q135), Some(5));
    event(&mut world, shegfield, Q135, "30068-11.html");
    assert!(!quest_completed(&world, PLAYER, Q135), "F170");
    talk(&mut world, shegfield, Q135);
    event(&mut world, shegfield, Q135, "30068-11.html");
    assert!(quest_completed(&world, PLAYER, Q135));
    assert_eq!(item_count(&world, PLAYER, 10334), 1, "the badge");
}
