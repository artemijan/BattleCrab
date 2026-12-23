//! Istina's Cavern (instances 169 and 170), Rumiese, and her quests (149, 150,
//! 10703).

use super::ai_others_tests::first_talk;
use super::instance_script_tests::door_open;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, npc_here};
use super::tauti_tests::{RAID, alive, appear, casts, give_quest, raid, strike};
use super::*;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::model::npc::AggroList;

const SCRIPT: &str = "IstinaCavern";
const RUMIESE: i32 = 33151;
const INSIDE: i32 = 33293;
const BALLISTA: i32 = 19021;
const ERUPTION: i32 = 18919;
const CREATION: i32 = 23125;
const DOOR: i32 = 14220100;
const CONTROL_DEVICE: i32 = 17608;
const Q149: &str = "Q00149_PrimalMotherIstina";
const Q150: &str = "Q00150_ExtremeChallengePrimalMotherResurrected";
const Q10703: &str = "Q10703_BottleOfIstinasSoul";

fn level_all(world: &mut World, level: i32) {
    for member in RAID {
        set_level(world, member, level);
    }
}

/// The raid through Rumiese's door.
fn enter(world: &mut World, button: &str) -> i32 {
    let rumiese = npc_here(world, RUMIESE);
    event(world, rumiese, SCRIPT, button);
    let id = instance_of(world, PLAYER);
    assert_ne!(id, 0);
    appear(world);
    for member in RAID {
        assert_eq!(instance_of(world, member), id);
    }
    id
}

/// From the first blow until the ballista stands ready; returns Istina.
fn fight(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, id: i32, npc: i32) -> i32 {
    let istina = alive(world, id, npc)[0];
    let rumiese = alive(world, id, INSIDE)[0];
    let beside = pos_of(world, rumiese).unwrap();
    set_position(world, PLAYER, beside);
    drain(rx);
    first_talk(world, rumiese);
    assert!(any_html(rx).contains("leaveInstance"));
    event(world, rumiese, SCRIPT, "battleTeleport");
    assert!(
        pos_of(world, PLAYER).unwrap().1 < 145_000,
        "not before the fight"
    );
    event(world, rumiese, SCRIPT, "giveDevice");
    event(world, rumiese, SCRIPT, "giveDevice");
    assert_eq!(item_count(world, PLAYER, CONTROL_DEVICE), 1);
    assert!(door_open(world, id, DOOR));

    strike(world, istina, 0.99);
    assert_eq!(world.instances.status(id), 1);
    assert!(!door_open(world, id, DOOR));
    set_position(world, PLAYER, beside);
    event(world, rumiese, SCRIPT, "battleTeleport");
    appear(world);
    assert!(pos_of(world, PLAYER).unwrap().1 > 146_000);

    // No tank: the blow at once; and the reflection after it (F229).
    let cast = casts(world, istina, None, 12);
    assert!(cast.contains(&14219) && cast.contains(&14215), "{cast:?}");
    assert!(!cast.contains(&14218), "{cast:?}");
    assert!(has_buff(world, istina, 14215));
    // A tank is marked, and struck ten seconds later. The mark is a debuff,
    // which an invulnerable tank would block (`isDebuffBlocked`): this one
    // only cannot die.
    world.objects.add_components(
        &PLAYER,
        AdminFlags {
            undying: true,
            ..Default::default()
        },
    );
    world
        .objects
        .get_component_mut::<model::Player>(&PLAYER)
        .unwrap()
        .class_id = 90;
    let cast = casts(world, istina, None, 45);
    let deaths: Vec<i32> = cast
        .into_iter()
        .filter(|s| [14218, 14219].contains(s))
        .collect();
    // Nor does she hate herself for her own reflection.
    let hated = world.objects.get_component::<AggroList>(&istina).unwrap();
    assert!(!hated.0.contains_key(&istina));
    assert_eq!(deaths, [14218, 14219]);

    strike(world, istina, 0.8);
    let cast = casts(world, istina, None, 15);
    assert!(cast.iter().any(|s| (14212..=14214).contains(s)), "{cast:?}");
    for ratio in [0.6, 0.5] {
        strike(world, istina, ratio);
    }
    let mut cast = Vec::new();
    let mut acid = 0;
    for _ in 0..30 {
        strike(world, istina, 0.5);
        cast.extend(casts(world, istina, None, 10));
        acid = acid.max(alive(world, id, ERUPTION).len());
    }
    assert!(cast.contains(&14221), "{cast:?}");
    assert!(acid > 0);
    assert_eq!(!alive(world, id, CREATION).is_empty(), npc == 29196);

    // She cannot be killed: one percent left, and the ballista comes.
    strike(world, istina, 0.3);
    strike(world, istina, 0.005);
    assert_eq!(world.instances.status(id), 2);
    assert!(door_open(world, id, DOOR));
    assert!(alive(world, id, ERUPTION).is_empty() && alive(world, id, CREATION).is_empty());
    assert_eq!(alive(world, id, BALLISTA).len(), 1);
    assert_eq!(alive(world, id, npc), [istina]);
    istina
}

fn hit_ballista(world: &mut World, id: i32, damage: f64) {
    let ballista = alive(world, id, BALLISTA)[0];
    let at = pos_of(world, ballista).unwrap();
    set_position(world, PLAYER, at);
    combat::npc_receive_damage(world, ballista, PLAYER, damage, combat::DamageHit::SKILL);
}

#[test]
fn the_common_cavern_and_q149() {
    let (mut world, mut rx, _) = raid();
    level_all(&mut world, 89);
    let rumiese = npc_here(&mut world, INSIDE);
    assert!(page(&mut world, &mut rx, rumiese, Q149).contains("90"));
    level_all(&mut world, 95);
    talk(&mut world, rumiese, Q149);
    event(&mut world, rumiese, Q149, "33293-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q149), Some(1));
    event(&mut world, rumiese, Q149, "reward_9546");
    assert_eq!(item_count(&world, PLAYER, 9546), 0);
    give_quest(&mut world, RAID[13], Q149, "1");
    let door = npc_here(&mut world, RUMIESE);
    drain(&mut rx);
    first_talk(&mut world, door);
    assert!(any_html(&mut rx).contains("enterInstanceCommon"));

    set_level(&mut world, RAID[13], 96);
    event(&mut world, door, SCRIPT, "enterInstanceCommon");
    assert_eq!(instance_of(&world, PLAYER), 0);
    set_level(&mut world, RAID[13], 95);
    let id = enter(&mut world, "enterInstanceCommon");
    fight(&mut world, &mut rx, id, 29195);

    // Not before the countdown is over.
    hit_ballista(&mut world, id, 4e7);
    pass(&mut world, 17);
    // F229: three quarters and more, where the sum overflowed.
    for _ in 0..200 {
        hit_ballista(&mut world, id, 4e5);
    }
    // Whoever did the most leaves before the end.
    let beside = pos_of(&world, PLAYER).unwrap();
    set_position(&mut world, RAID[13], beside);
    pass(&mut world, 33);
    assert_eq!(world.instances.status(id), 3);
    let rumiese = alive(&world, id, INSIDE)[0];
    for _ in 0..2 {
        event(&mut world, rumiese, SCRIPT, "giveReward");
    }
    assert_eq!(item_count(&world, PLAYER, 30371), 1);
    instances::exit(&mut world, PLAYER);
    pass(&mut world, 24);
    assert!(alive(&world, id, 29195).is_empty());
    assert_eq!(quest_cond(&world, RAID[13], Q149), Some(2), "F229");
}

#[test]
fn an_istina_the_ballista_missed_gets_away() {
    let (mut world, mut rx, _) = raid();
    give_quest(&mut world, RAID[13], Q150, "1");
    let id = enter(&mut world, "enterInstanceExtreme");
    fight(&mut world, &mut rx, id, 29196);
    // Nobody charges it.
    pass(&mut world, 75);
    assert_eq!(world.instances.status(id), 4);
    assert!(alive(&world, id, 29196).is_empty());
    assert_eq!(quest_cond(&world, RAID[13], Q150), Some(1), "F229");
    let rumiese = alive(&world, id, INSIDE)[0];
    event(&mut world, rumiese, SCRIPT, "giveReward");
    assert_eq!(item_count(&world, PLAYER, 30374), 0);
}

#[test]
fn the_extreme_cavern_and_q150_twice() {
    let (mut world, mut rx, _) = raid();
    let rumiese = npc_here(&mut world, INSIDE);
    talk(&mut world, rumiese, Q150);
    event(&mut world, rumiese, Q150, "33293-04.htm");
    let id = enter(&mut world, "enterInstanceExtreme");
    fight(&mut world, &mut rx, id, 29196);
    pass(&mut world, 17);
    for _ in 0..100 {
        hit_ballista(&mut world, id, 4e6);
    }
    pass(&mut world, 57);
    assert_eq!(world.instances.status(id), 3);
    assert_eq!(quest_cond(&world, PLAYER, Q150), Some(2));
    let rumiese = alive(&world, id, INSIDE)[0];
    event(&mut world, rumiese, SCRIPT, "giveReward");
    assert_eq!(item_count(&world, PLAYER, 30374), 1);
    event(&mut world, rumiese, Q150, "33293-07.html");
    assert!(quest_completed(&world, PLAYER, Q150));
    assert_eq!(item_count(&world, PLAYER, 34883), 1);

    // The bottle for another go.
    set_level(&mut world, PLAYER, 97);
    talk(&mut world, rumiese, Q10703);
    drain(&mut rx);
    event(&mut world, rumiese, Q10703, "33293-05.html");
    assert!(any_html(&mut rx).contains("33293-06.html"), "F229");
    event(&mut world, rumiese, Q10703, "33293-06.html");
    assert!(quest_completed(&world, PLAYER, Q10703));
    assert_eq!(item_count(&world, PLAYER, 34883), 0);
    talk(&mut world, rumiese, Q150);
    event(&mut world, rumiese, Q150, "33293-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q150), Some(1));
}
