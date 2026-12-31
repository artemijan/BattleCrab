//! The admin commands on any creature: NPCs, doors, pets and servitors as
//! well as players.

use super::admin_player_commands_tests::{GM, PL, aim, gm_and_player, gm_cmd};
use super::npc_tests::assert_shows;
use super::*;

use crate::game_loop::space::visibility::hidden_from;
use data::model::components::combat::{Casting, TargetRef};
use data::model::components::player::{AdminFlags, AdminVisuals};
use data::model::components::space::HiddenNpc;
use data::model::components::summons::{PetOf, ServitorStat};

const MOB_ID: i32 = 90_701;

/// A GM by the test door at (100, 0, -100), with the door targeted.
fn gm_at_door() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, _db, gm, _pl) = gm_and_player();
    set_position(&mut world, GM, (200, 0, -100));
    set_position(&mut world, PL, (250, 0, -100));
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(26_000_001, data::door_data::DoorOpenMethod::None),
    );
    aim(&mut world, door);
    (world, gm, door)
}

/// `//setundying` and `//setinvis` take an NPC, and `//ave_abnormal`'s
/// radius form reaches NPCs.
#[test]
fn undying_invis_and_ave_reach_npcs() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    register_npc_vitals(&mut world, MOB_ID, "Monster", 1, 100.0, 50.0);
    let npc =
        crate::game_loop::npc::spawn::spawn_npc_at(&mut world, MOB_ID, 1200, 1000, 0, 0).unwrap();
    aim(&mut world, npc);
    drain(&mut gm);

    gm_cmd(&mut world, "setundying");
    assert!(world.comp::<AdminFlags>(npc).undying);
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.starts_with("You made ") && t.ends_with(" undying."))
    );

    gm_cmd(&mut world, "setinvis");
    assert!(world.objects.has_component::<HiddenNpc>(&npc));
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t.ends_with(" invisible."))
    );
    gm_cmd(&mut world, "setinvis");
    assert!(!world.objects.has_component::<HiddenNpc>(&npc));

    world.objects.add_components(&GM, TargetRef(None));
    gm_cmd(&mut world, "ave_abnormal STEALTH 500");
    assert!(
        world
            .objects
            .get_component::<AdminVisuals>(&npc)
            .is_some_and(|v| !v.0.is_empty()),
        "the NPC in range takes the effect"
    );
}

/// `//setundying` on a door: Java's `Door` is a `Creature`, and its HP stops
/// at 1 (`CreatureStatus.reduceHp`).
#[test]
fn setundying_holds_a_door_at_one_hp() {
    let (mut world, mut gm, door) = gm_at_door();
    gm_cmd(&mut world, "setundying");
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&door)
            .is_some_and(|f| f.undying)
    );
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t == "You made test_door undying."),
        "the door is named by its template"
    );
    let broke = crate::game_loop::siege::damage_door(&mut world, door, 5000);
    assert!(!broke);
    assert_eq!(world.comp::<data::model::door::Door>(door).current_hp, 1);
}

/// `//setinvis` on a door hides it from players who are no GM; shown again
/// it is visible to all.
#[test]
fn setinvis_hides_a_door_from_players() {
    let (mut world, _gm, door) = gm_at_door();
    gm_cmd(&mut world, "setinvis");
    assert!(world.objects.has_component::<HiddenNpc>(&door));
    assert!(hidden_from(&world, door, PL));
    assert!(!hidden_from(&world, door, GM));
    gm_cmd(&mut world, "setinvis");
    assert!(!hidden_from(&world, door, PL));
}

/// `//ave_abnormal` on a door puts the effect on it (Java's door draws
/// nothing for it: `Creature.updateAbnormalVisualEffects` is empty).
#[test]
fn ave_abnormal_reaches_a_door() {
    let (mut world, mut gm, door) = gm_at_door();
    gm_cmd(&mut world, "ave_abnormal STEALTH");
    assert!(
        world
            .objects
            .get_component::<AdminVisuals>(&door)
            .is_some_and(|v| !v.0.is_empty())
    );
    assert!(
        texts(&drain(&mut gm))
            .iter()
            .any(|t| t == "test_door affected by STEALTH abnormal visual effect.")
    );
}

/// `//fight_calculator_show` against a targeted door: no `INVALID_TARGET`;
/// the door's column is its template HP and its zero regen.
#[test]
fn fight_calculator_takes_a_door() {
    let (mut world, mut gm, _door) = gm_at_door();
    gm_cmd(&mut world, "fight_calculator_show");
    let html = served_any_html(&mut gm).expect("the report");
    assert_shows(
        &html,
        &[
            (
                "</td><td>1000</td></tr><tr><td>die</td>",
                "the row above `die`",
            ),
            ("<tr><td>got regen</td><td>", "the `got regen` row"),
            (
                "</td><td>0</td></tr><tr><td>had HP</td>",
                "the row above `had HP`",
            ),
        ],
    );
}

/// A one-target Heal for the `//cast` tests, with a cast time.
fn heal_skill(world: &mut World) -> i32 {
    use data::model::skill::target::TargetType;
    const HEAL: i32 = 90_771;
    world
        .data
        .skill_data
        .insert_for_test(data::model::skill::Skill {
            id: HEAL,
            level: 1,
            name: "Test Heal".into(),
            target_type: TargetType::Target,
            hit_time: 2000,
            effects: vec![data::model::skill::effects::SkillEffect::Heal { power: 100.0 }],
            ..Default::default()
        });
    HEAL
}

/// `//castnow` applies the skill to what its target type picks, at once;
/// `//cast` goes through `doCast`, a cast bar first.
#[test]
fn cast_goes_through_do_cast_and_castnow_lands_at_once() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let heal = heal_skill(&mut world);
    {
        // The fixture's player has no HP pool; a heal is capped at max HP.
        let v = world.vitals_mut(PL);
        v.max_hp = 1000;
        v.cur_hp = 10.0;
    }
    // `checkUseConditions`: `getCurrentHp() <= hpConsume` refuses even a
    // skill that costs no HP, so the caster needs some.
    world.vitals_mut(GM).cur_hp = 100.0;
    aim(&mut world, PL);

    gm_cmd(&mut world, &format!("cast {heal} 1"));
    assert!(world.objects.has_component::<Casting>(&GM), "a cast bar");
    assert_eq!(hp(&world, PL), 10.0, "nothing yet");
    crate::game_loop::skills::cast::stop_casting(&mut world, GM);

    gm_cmd(&mut world, &format!("castnow {heal} 1"));
    assert!(hp(&world, PL) > 10.0, "healed at once");
    assert!(!world.objects.has_component::<Casting>(&GM));
}

/// `//add_level` on a servitor moves its `SummonStat`: the stat level, the
/// exp pulled into the new band, and HP/MP refilled.
#[test]
fn add_level_on_a_servitor_moves_its_stat() {
    use super::servitor_tests::{OWNER, PANTHER, servitor_world};
    let (mut world, _db, _l) = servitor_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world.data.experience = data::ExperienceData::load_from(data::DIST_GAME).into();
    let _rx = ingame_caster(&mut world, 1, OWNER, 0, 0);
    world.player_mut(OWNER).access_level = 100;
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0)
            .unwrap();
    world
        .objects
        .add_components(&OWNER, TargetRef(Some(servitor)));
    let exp_for = |world: &World, l: i32| world.data.experience.exp_for_level(l);
    assert_eq!(
        crate::game_loop::servitor::servitor_exp(&world, servitor, 20),
        exp_for(&world, 20),
        "the summon effect's exp"
    );
    world.vitals_mut(servitor).cur_hp = 1.0;
    gm_cmd(&mut world, "add_level 3");
    let stat = *world.comp::<ServitorStat>(servitor);
    assert_eq!(stat.level, 4);
    assert_eq!(stat.exp, exp_for(&world, 4));
    let v = world.vitals(servitor);
    assert_eq!(v.cur_hp, f64::from(v.max_hp), "refilled");

    gm_cmd(&mut world, "add_level -100");
    gm_cmd(&mut world, "add_level -100");
    assert_eq!(
        world.comp::<ServitorStat>(servitor).level,
        -96,
        "-196 is not a byte, and not level 60 either"
    );
}

/// A pet's owner, made a GM, with the pet targeted.
fn gm_with_pet() -> (World, i32, UnboundedReceiver<bytes::Bytes>) {
    use super::servitor_tests::{OWNER, servitor_world, summoned_pet};
    let (mut world, _db, _l) = servitor_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    let rx = ingame_caster(&mut world, 1, OWNER, 0, 0);
    world.player_mut(OWNER).access_level = 100;
    let pet = summoned_pet(&mut world);
    world.objects.add_components(&OWNER, TargetRef(Some(pet)));
    (world, pet, rx)
}

/// `//res` on a dead pet: `Pet.doRevive()`.
#[test]
fn res_revives_a_dead_pet() {
    let (mut world, pet, _rx) = gm_with_pet();
    crate::game_loop::npc::death::npc_do_die(&mut world, pet, super::servitor_tests::OWNER);
    assert!(world.vitals(pet).dead);
    gm_cmd(&mut world, "res");
    let v = world.vitals(pet);
    assert!(!v.dead, "up again");
    assert!(v.cur_hp > 0.0);
}

/// `//add_level` on a pet: `PetStat.addLevel`.
#[test]
fn add_level_raises_a_pet() {
    let (mut world, pet, _rx) = gm_with_pet();
    let level = |world: &World| world.comp::<PetOf>(pet).level;
    assert_eq!(level(&world), 1);
    gm_cmd(&mut world, "add_level 1");
    assert_eq!(level(&world), 2);
    gm_cmd(&mut world, "add_level 5");
    assert_eq!(level(&world), 2, "past the pet cap: refused");
}
