//! Round 19 parity: the instances of scripts batch 6 (Pailakas, the Seven
//! Signs, the past, the Nursery, the class-transfer instances), on the real
//! templates and htmls. See
//! `docs/salvation/parity-audit-2026-12-24-round19-pailaka-seven-signs.md`.

use super::*;
use crate::game_loop::space::instances;
use data::model::components::social::Quests;
use data::model::components::space::InMovie;
use data::model::quest::{QuestState, state};

const PLAYER: i32 = 7319;

const CHAMBER: &str = "ChamberOfProphecies";
const CHAMBER_TEMPLATE: i32 = 255;
const Q10753: &str = "Q10753_WindsOfFateChoices";
const GERETH: i32 = 33932;
const KAIN: i32 = 31639;
const PROPHECY_MACHINE: i32 = 39540;
const ERTHEIA: i32 = 6;
const STRATOMANCER: i32 = 187;
const FAERON: (i32, i32, i32) = (-80_565, 251_763, -3_080);

const Q10341: &str = "Q10341_DayOfDestinyHumansFate";
const VANGUARD_MEMBER: i32 = 33165;
const HIDEOUT_OF_THE_DAWN: i32 = 113;
const GIRAN: (i32, i32, i32) = (147_450, 26_740, -2_200);

const BELIS: i32 = 178;
const OFFICER: i32 = 19155;
const NEMERTESS: i32 = 22984;
const BELIS_OUTSIDE: (i32, i32, i32) = (-111_782, 231_892, -3_178);

fn world_at(
    spot: (i32, i32, i32),
    level: i32,
    race: i32,
    class_id: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    world.cfg.character.maximum_player_level = 111;
    let rx = ingame_player(&mut world, 1, PLAYER, spot.0, spot.1, spot.2);
    set_level_race_class(&mut world, PLAYER, level, race, class_id);
    let exp = world.data.experience.exp_for_level(level);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .exp = exp;
    (world, rx)
}

fn set_quest(world: &mut World, quest: &str, cond: i32) {
    let mut vars = rustc_hash::FxHashMap::default();
    vars.insert("cond".to_string(), cond.to_string());
    world
        .objects
        .get_component_mut::<Quests>(&PLAYER)
        .unwrap()
        .0
        .insert(
            quest.to_string(),
            QuestState {
                state: state::STARTED,
                vars,
            },
        );
}

fn spawn_by(world: &mut World, npc_id: i32) -> i32 {
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, p.x + 50, p.y, p.z, 0).expect("spawned")
}

fn click(world: &mut World, npc: i32, script: &str, what: &str) {
    stand_by(world, PLAYER, npc);
    event(world, npc, script, what);
}

fn chamber_page(file: &str, npc: i32) -> String {
    dist_page(
        &format!("data/scripts/instances/ChamberOfProphecies/{file}"),
        npc,
    )
}

/// An Ertheia Stratomancer at Gereth with Q10753 on `cond`.
fn at_gereth(level: i32, cond: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = world_at(FAERON, level, ERTHEIA, STRATOMANCER);
    set_quest(&mut world, Q10753, cond);
    give_item(&mut world, PLAYER, 9_000_001, PROPHECY_MACHINE, 1);
    let gereth = spawn_by(&mut world, GERETH);
    (world, rx, gereth)
}

/// Kain's farewell (`exit`, cond 17) waits for the wizard's last page: Java
/// offered it from status 5, before the Grail, and a player who took it left
/// without the Atelia Queen Navari asks for.
#[test]
fn kains_farewell_waits_for_the_wizard() {
    let (mut world, mut rx, gereth) = at_gereth(85, 14);
    click(&mut world, gereth, CHAMBER, "enterInstance");
    let id = world
        .instances
        .allowed_instance_of(PLAYER)
        .expect("entered");
    assert_eq!(
        world.instances.get(id).unwrap().template_id,
        CHAMBER_TEMPLATE
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10753), Some(16));
    let kain = in_world(&world, id, KAIN)[0];

    world.instances.set_status(id, 5);
    drain(&mut rx);
    click(&mut world, kain, CHAMBER, "status");
    assert_eq!(
        served_html(&mut rx),
        Some(chamber_page("31639-01.html", kain))
    );
    click(&mut world, kain, CHAMBER, "exit");
    assert_eq!(quest_cond(&world, PLAYER, Q10753), Some(16));
    advance_ticks(&mut world, 31);
    assert_eq!(game_loop::helpers::instance_of(&world, PLAYER), id);

    world.instances.set_status(id, 6);
    drain(&mut rx);
    click(&mut world, kain, CHAMBER, "status");
    assert_eq!(
        served_html(&mut rx),
        Some(chamber_page("31639-02.html", kain))
    );
    click(&mut world, kain, CHAMBER, "exit");
    assert_eq!(quest_cond(&world, PLAYER, Q10753), Some(17));
}

/// Gereth's entry moves the quest to cond 16 only from his step and only
/// when the chamber lets the player in.
#[test]
fn the_chamber_entry_sets_cond_16_only_when_it_lets_in() {
    // Past Gereth: nothing happens.
    let (mut world, _rx, gereth) = at_gereth(85, 17);
    click(&mut world, gereth, CHAMBER, "enterInstance");
    assert!(world.instances.allowed_instance_of(PLAYER).is_none());
    assert_eq!(quest_cond(&world, PLAYER, Q10753), Some(17));
    assert_eq!(item_count(&world, PLAYER, PROPHECY_MACHINE), 1);

    // Refused by the template's level 85: the step and the machine stay.
    let (mut world, _rx, gereth) = at_gereth(84, 14);
    click(&mut world, gereth, CHAMBER, "enterInstance");
    assert!(world.instances.allowed_instance_of(PLAYER).is_none());
    assert_eq!(quest_cond(&world, PLAYER, Q10753), Some(14));
    assert_eq!(item_count(&world, PLAYER, PROPHECY_MACHINE), 1);
}

/// The Vanguard Member's entry sets cond 5 only when the player gets in.
#[test]
fn the_incubator_entry_refused_keeps_the_step() {
    let (mut world, _rx) = world_at(GIRAN, 76, 0, 2);
    set_quest(&mut world, Q10341, 4);
    let other = instances::enter_instance(&mut world, PLAYER, 0, HIDEOUT_OF_THE_DAWN)
        .expect("in the hideout");
    let vanguard = spawn_by(&mut world, VANGUARD_MEMBER);
    click(&mut world, vanguard, "EvilIncubator", "enterInstance");
    assert_eq!(world.instances.allowed_instance_of(PLAYER), Some(other));
    assert_eq!(quest_cond(&world, PLAYER, Q10341), Some(4));
}

/// Nemertess killed by a player without Q10331 still leaves, plays the
/// ending and sends the officer on (Java threw on the missing quest).
#[test]
fn nemertess_falls_the_same_without_the_quest() {
    let (mut world, _rx) = world_at(BELIS_OUTSIDE, 20, 0, 0);
    let id = instances::enter_instance(&mut world, PLAYER, 0, BELIS).expect("entered");
    let officer = in_world(&world, id, OFFICER)[0];
    stand_by(&mut world, PLAYER, officer);
    world.instances.set_status(id, 7);
    click(&mut world, officer, "LabyrinthOfBelis", "room4");
    world.objects.remove_component::<InMovie>(&PLAYER);
    advance_ticks(&mut world, 500);
    let nemertess = in_world(&world, id, NEMERTESS)[0];

    game_loop::npc::death::npc_do_die(&mut world, nemertess, PLAYER);
    assert!(in_world(&world, id, NEMERTESS).is_empty(), "deleteMe");
    assert_eq!(
        world
            .objects
            .get_component::<InMovie>(&PLAYER)
            .map(|m| m.movie_id),
        Some(44)
    );
    advance_ticks(&mut world, 300);
    assert_eq!(world.instances.status(id), 9);
}
