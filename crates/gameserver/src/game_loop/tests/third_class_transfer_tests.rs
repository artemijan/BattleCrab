//! The Salvation third class transfer: Day of Destiny (10341–10346) and its
//! instance, the Evil Incubator (185), on the real templates and htmls.

use super::*;
use crate::game_loop::testutils::story::{PLAYER, npc_here, ti_world};
use data::model::components::social::Quests;

const Q10341: &str = "Q10341_DayOfDestinyHumansFate";
const INCUBATOR: i32 = 185;

const ORVEN: i32 = 30857;
const QUARTERMASTER: i32 = 33407;
const VANGUARD_MEMBER: i32 = 33165;
const VANGUARDS: [i32; 4] = [33166, 33167, 33168, 33169];
const ADOLPH: i32 = 33170;
const ALICE: i32 = 33171;
const BARTON: i32 = 33172;
const HAYUK: i32 = 33173;
const ELIYAH: i32 = 33174;
const MONSTERS: [i32; 5] = [27430, 27431, 27432, 27433, 27434];
const GLADIATOR_BOSS: i32 = 27426;

const HUMAN_TAG: i32 = 17748;
const GLADIATOR_PENDANT: i32 = 17484;
const SOE: i32 = 736;

const HUMAN: i32 = 0;
const WARRIOR: i32 = 1;
const GLADIATOR: i32 = 2;
const DUELIST: i32 = 88;

/// A level-76 Human Gladiator.
fn destiny_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(76);
    set_level_race_class(&mut world, PLAYER, 76, HUMAN, GLADIATOR);
    // The payout's exp recomputes the level from the total.
    let exp = world.data.experience.exp_for_level(76);
    world.player_mut(PLAYER).exp = exp;
    (world, rx)
}

/// The event with the player next to the NPC, wherever that is.
fn event_beside(world: &mut World, npc: i32, script: &str, event: &str) {
    stand_by(world, PLAYER, npc);
    bypass(world, 1, &format!("npc_{npc}_Script {script} {event}"));
}

fn talk_beside(world: &mut World, npc: i32, script: &str) {
    stand_by(world, PLAYER, npc);
    bypass(world, 1, &format!("npc_{npc}_Script {script}"));
}

fn page(file: &str, npc: i32) -> String {
    dist_page(
        &format!("data/scripts/quests/Q10341_DayOfDestinyHumansFate/{file}"),
        npc,
    )
}

fn instance_page(file: &str, npc: i32) -> String {
    dist_page(&format!("data/scripts/instances/EvilIncubator/{file}"), npc)
}

fn cond(world: &World) -> Option<i32> {
    quest_cond(world, PLAYER, Q10341)
}

fn alive_monsters(world: &World, id: i32) -> Vec<i32> {
    MONSTERS
        .iter()
        .flat_map(|&m| in_world(world, id, m))
        .filter(|&oid| !game_loop::helpers::is_dead(world, oid))
        .collect()
}

fn wave(world: &World, id: i32) -> i64 {
    world.instances.get_var(id, "WORLD_WAVE")
}

/// A started Q10341 at cond 4: the tags collected and handed in.
fn ready_for_the_incubator() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = destiny_world();
    let orven = npc_here(&mut world, ORVEN);
    talk_beside(&mut world, orven, Q10341);
    event_beside(&mut world, orven, Q10341, "30857-05.htm");
    let qm = npc_here(&mut world, QUARTERMASTER);
    event_beside(&mut world, qm, Q10341, "33407-02.html");
    for id in VANGUARDS {
        let v = npc_here(&mut world, id);
        event_beside(&mut world, v, Q10341, "collectTag");
    }
    event_beside(&mut world, qm, Q10341, "33407-05.html");
    assert_eq!(cond(&world), Some(4));
    (world, rx)
}

/// Orven turns away a first class (`-12`), a low level and another race
/// (`-11`), and offers the quest to a level-76 Gladiator.
#[test]
fn orven_gates_on_level_race_and_class_group() {
    let (mut world, mut rx) = destiny_world();
    let orven = npc_here(&mut world, ORVEN);
    set_level_class(&mut world, PLAYER, 76, WARRIOR);
    drain(&mut rx);
    talk_beside(&mut world, orven, Q10341);
    assert_eq!(any_html(&mut rx), page("30857-12.html", orven));

    set_level_class(&mut world, PLAYER, 75, GLADIATOR);
    talk_beside(&mut world, orven, Q10341);
    assert_eq!(any_html(&mut rx), page("30857-11.html", orven));

    const ELF: i32 = 1;
    const TEMPLE_KNIGHT: i32 = 20;
    set_level_race_class(&mut world, PLAYER, 76, ELF, TEMPLE_KNIGHT);
    talk_beside(&mut world, orven, Q10341);
    assert_eq!(any_html(&mut rx), page("30857-11.html", orven));

    set_level_race_class(&mut world, PLAYER, 76, HUMAN, GLADIATOR);
    talk_beside(&mut world, orven, Q10341);
    assert_eq!(any_html(&mut rx), page("30857-01.htm", orven));
}

/// The Quartermaster's errand: one race tag per fallen Vanguard, the same
/// Vanguard twice gives nothing, and the fourth tag makes cond 3. Handing
/// them in takes the tags and makes cond 4.
#[test]
fn the_four_vanguard_tags() {
    let (mut world, mut rx) = destiny_world();
    let orven = npc_here(&mut world, ORVEN);
    talk_beside(&mut world, orven, Q10341);
    event_beside(&mut world, orven, Q10341, "30857-05.htm");
    assert_eq!(cond(&world), Some(1));
    assert_eq!(
        quest_var_int(&world, PLAYER, Q10341, "STARTED_CLASS"),
        GLADIATOR
    );

    let qm = npc_here(&mut world, QUARTERMASTER);
    event_beside(&mut world, qm, Q10341, "33407-02.html");
    assert_eq!(cond(&world), Some(2));

    let first = npc_here(&mut world, VANGUARDS[0]);
    drain(&mut rx);
    event_beside(&mut world, first, Q10341, "collectTag");
    // The tag's inventory update leads with an EX packet, which `any_html`
    // would misread as a quest window.
    assert_eq!(
        served_html(&mut rx).unwrap_or_default(),
        page("vanguard-02.html", first)
    );
    event_beside(&mut world, first, Q10341, "collectTag");
    assert_eq!(any_html(&mut rx), page("vanguard-03.html", first));
    assert_eq!(item_count(&world, PLAYER, HUMAN_TAG), 1);

    for &id in &VANGUARDS[1..] {
        let v = npc_here(&mut world, id);
        event_beside(&mut world, v, Q10341, "collectTag");
    }
    assert_eq!(item_count(&world, PLAYER, HUMAN_TAG), 4);
    assert_eq!(cond(&world), Some(3));

    event_beside(&mut world, qm, Q10341, "33407-05.html");
    assert_eq!(cond(&world), Some(4));
    assert_eq!(item_count(&world, PLAYER, HUMAN_TAG), 0);
}

/// The whole Evil Incubator run, then Orven's transfer into a Duelist.
#[test]
fn a_gladiator_fights_through_the_incubator_and_becomes_a_duelist() {
    let (mut world, mut rx) = ready_for_the_incubator();
    let member = npc_here(&mut world, VANGUARD_MEMBER);
    world.objects.add_components(
        &PLAYER,
        data::model::components::player::LastFolkNpc(member),
    );
    event_beside(&mut world, member, "EvilIncubator", "enterInstance");
    let id = world
        .instances
        .allowed_instance_of(PLAYER)
        .expect("entered");
    assert_eq!(world.instances.get(id).unwrap().template_id, INCUBATOR);
    assert_eq!(cond(&world), Some(5));

    let adolph = in_world(&world, id, ADOLPH)[0];
    event_beside(&mut world, adolph, "EvilIncubator", "33170-02.html");
    assert_eq!(cond(&world), Some(6));

    // Pick Barton and Hayuk; Alice and Eliyah are sent away.
    let barton = in_world(&world, id, BARTON)[0];
    let hayuk = in_world(&world, id, HAYUK)[0];
    event_beside(&mut world, barton, "EvilIncubator", "selectHelper");
    assert_eq!(cond(&world), Some(6));
    event_beside(&mut world, hayuk, "EvilIncubator", "selectHelper");
    assert_eq!(cond(&world), Some(7));
    assert!(in_world(&world, id, ALICE).is_empty());
    assert!(in_world(&world, id, ELIYAH).is_empty());
    assert_eq!(in_world(&world, id, BARTON), vec![barton]);
    let at = *world.position(barton);
    assert_eq!((at.x, at.y), (56005, -175536));

    event_beside(&mut world, adolph, "EvilIncubator", "teamSelected");
    assert_eq!(cond(&world), Some(8));
    assert!(alive_monsters(&world, id).is_empty());
    advance_ticks(&mut world, 60);
    assert_eq!(wave(&world, id), 2);
    assert_eq!(alive_monsters(&world, id).len(), 5, "wave_1");
    // `managerWorldAttack`: the picked officers go for the new monsters.
    let wave_1 = alive_monsters(&world, id);
    for officer in [barton, hayuk] {
        let ai = world.comp::<data::model::npc::NpcAi>(officer);
        assert_eq!(ai.intention, data::model::npc::NpcIntention::Attack);
        assert!(
            wave_1.contains(&ai.target),
            "officer {officer} attacks a wave monster"
        );
    }

    // Waves 1–6 follow one another as each is cleared; then the pause.
    for next in 3..=8 {
        for mob in alive_monsters(&world, id) {
            game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
        }
        advance_ticks(&mut world, 60);
        assert_eq!(wave(&world, id), next);
    }
    assert_eq!(cond(&world), Some(9));

    drain(&mut rx);
    event_beside(&mut world, adolph, "EvilIncubator", "giveItem");
    assert_eq!(cond(&world), Some(10));
    assert_eq!(item_count(&world, PLAYER, GLADIATOR_PENDANT), 1);
    assert_eq!(
        served_html(&mut rx).unwrap_or_default(),
        instance_page("33170-06.html", adolph)
    );

    // Waves 8–15 come every 20 s whatever is left standing; 15 brings the
    // Gladiator's Death Wound.
    event_beside(&mut world, adolph, "EvilIncubator", "resumeFight");
    assert_eq!(cond(&world), Some(11));
    assert_eq!(wave(&world, id), 9);
    for next in 10..=16 {
        advance_ticks(&mut world, 210);
        assert_eq!(wave(&world, id), next);
    }
    let boss = in_world(&world, id, GLADIATOR_BOSS);
    assert_eq!(boss.len(), 1);
    game_loop::npc::death::npc_do_die(&mut world, boss[0], PLAYER);
    assert_eq!(cond(&world), Some(12));

    talk_beside(&mut world, adolph, "EvilIncubator");
    assert_eq!(cond(&world), Some(13));
    assert_eq!(item_count(&world, PLAYER, SOE), 1);

    // Out of the instance, Orven does the transfer.
    game_loop::space::instances::exit(&mut world, PLAYER);
    let orven = npc_here(&mut world, ORVEN);
    drain(&mut rx);
    talk_beside(&mut world, orven, Q10341);
    assert_eq!(any_html(&mut rx), page("30857-07.html", orven));
    event_beside(&mut world, orven, Q10341, "nextClassInfo");
    assert_eq!(any_html(&mut rx), page("class_preview_duelist.html", orven));

    event_beside(&mut world, orven, Q10341, "classTransfer");
    assert_eq!(class_id(&world, PLAYER), DUELIST);
    assert_eq!(
        served_html(&mut rx).unwrap_or_default(),
        page("30857-09.html", orven)
    );
    assert_eq!(item_count(&world, PLAYER, GLADIATOR_PENDANT), 0);
    assert_eq!(item_count(&world, PLAYER, 46852), 1, "Paulina's set");
    assert!(
        world
            .objects
            .get_component::<Quests>(&PLAYER)
            .is_none_or(|q| !q.0.contains_key(Q10341)),
        "exitQuest(true): repeatable, so the state is dropped"
    );
}
